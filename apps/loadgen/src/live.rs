//! What one session keeps while it runs, across reconnects: the messages
//! it heard per channel, its sends awaiting a reply (each with its
//! idempotency key and payload, so it can go again unchanged), the
//! answers it got, the last message it sent per channel (every
//! [`REPLY_EVERY`]th send replies to it, 7.2: a reply heard without its
//! quote is an error; every [`MENTION_EVERY`]th mentions its sender, 7.4:
//! a mention the server didn't keep is an error), and, for `soak`, how far it has every channel
//! (its cursor), which messages came by catch-up, and what it needs to
//! resume ([`Resumption`]).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use kizuna_contract_envelope::{Body, Control, ErrorCode, Frame, Reply, v1::control, v1::reply};
use kizuna_contract_messaging::{self as messaging, Message as _};
use uuid::Uuid;

use crate::backoff;
use crate::ledger::{self, Entry, Receipts};
use crate::resumption::Resumption;
use crate::session::{Outcome, Plan, keyed};
use crate::shared::Shared;

/// Every this many sends of a session, one replies to the last message
/// it sent in that channel (slice 7.2), so the message path carries
/// replies and their quotes.
pub const REPLY_EVERY: u64 = 4;

/// Every this many sends of a session, one mentions its sender (a member,
/// so the server keeps it; slice 7.4), so the message path carries the
/// mention checks.
pub const MENTION_EVERY: u64 = 5;

/// A send that has no answer yet.
#[derive(Debug, Clone)]
pub struct Pending {
    pub message: u64,
    pub channel: usize,
    /// When it first went out.
    pub sent: Instant,
    /// Its idempotency key (16 bytes), the same on every try.
    pub key: Vec<u8>,
    /// Its payload, the same bytes on every try (the server's idempotency
    /// compares their hash).
    pub payload: Vec<u8>,
    /// It went out more than once: its reply time isn't a latency.
    pub again: bool,
    /// Refusals so far (each retry waits longer).
    pub refusals: u32,
}

/// What a frame means for the connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Carry,
    /// The server told the session to go (`Control`).
    Go(control::Action),
}

/// What recovering cost one session (`soak`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Recovered {
    /// Messages delivered by catch-up.
    pub caught_up: u64,
    /// Messages heard both live and by catch-up (kept once: the overlap a
    /// client expects, not a duplicate).
    pub overlaps: u64,
    /// Sends that went again after a reconnect.
    pub resent: u64,
    /// Sends that went again after a retryable refusal.
    pub retried: u64,
    /// Reconnects the server resumed (what was missed replayed).
    pub resumed: u64,
    /// Reconnects it couldn't resume: caught up by resync instead.
    pub resynced: u64,
    /// `Control.Resync`s acted on without reconnecting (events were left
    /// out while the session was behind).
    pub resynced_live: u64,
    /// Channels a resync said to reload (read again from history).
    pub reloads: u64,
}

/// Whether a refusal may go again unchanged, by the client's rule
/// (`client/core`'s `BackendError`): `RATE_LIMITED` (after its
/// `retry_after_ms`) and `UNAVAILABLE` (a dependency down, or its breaker
/// open) did nothing and may work later. Anything else (invalid,
/// forbidden, not found, internal, unknown) won't change by trying again.
#[must_use]
pub fn retryable(code: ErrorCode) -> bool {
    matches!(code, ErrorCode::RateLimited | ErrorCode::Unavailable)
}

pub struct Live<'a> {
    pub index: usize,
    /// Who this session is.
    me: Uuid,
    pub shared: &'a Shared,
    /// Channel id → the run's channel number, and back.
    numbers: HashMap<Uuid, usize>,
    ids: HashMap<usize, Uuid>,
    heard: HashMap<usize, Vec<Entry>>,
    /// Sends awaiting their reply, by `req_id`.
    pending: HashMap<u64, Pending>,
    acknowledged: Vec<(usize, Entry)>,
    /// Per channel, the id of the last of its own messages acknowledged:
    /// what its next reply answers.
    last_sent: HashMap<usize, Vec<u8>>,
    /// Sends so far (every [`REPLY_EVERY`]th is a reply).
    sends: u64,
    /// The last `req_id` used on this session.
    pub req: u64,
    /// Retry retryable refusals (`soak`); `run` counts every refusal.
    retry_refusals: bool,
    /// Refused sends waiting to go again: (when, the send).
    deferred: Vec<(Instant, Pending)>,
    /// Per channel: the seq up to which this session has everything.
    cursor: HashMap<usize, u64>,
    /// Channels not caught up since the connection dropped: what they hear
    /// live doesn't move their cursor (there may be a gap before it).
    behind: HashSet<usize>,
    /// (channel, seq) of the messages that came by catch-up.
    caught: HashSet<(usize, u64)>,
    pub recovered: Recovered,
    pub resumption: Resumption,
}

impl<'a> Live<'a> {
    pub fn new(plan: &Plan, shared: &'a Shared, retry_refusals: bool) -> Self {
        Self {
            index: plan.index,
            me: plan.principal,
            shared,
            numbers: plan.channels.iter().map(|(n, id)| (*id, *n)).collect(),
            ids: plan.channels.iter().copied().collect(),
            heard: HashMap::new(),
            pending: HashMap::new(),
            acknowledged: Vec::new(),
            last_sent: HashMap::new(),
            sends: 0,
            req: 1_000,
            retry_refusals,
            deferred: Vec::new(),
            cursor: HashMap::new(),
            behind: HashSet::new(),
            caught: HashSet::new(),
            recovered: Recovered::default(),
            resumption: Resumption::default(),
        }
    }

    /// A new `req_id`.
    pub fn next_req(&mut self) -> u64 {
        self.req += 1;
        self.req
    }

    /// This session's channels: (the run's number, id).
    #[must_use]
    pub fn channels(&self) -> Vec<(usize, Uuid)> {
        let mut v: Vec<(usize, Uuid)> = self.ids.iter().map(|(n, id)| (*n, *id)).collect();
        v.sort_unstable();
        v
    }

    /// Handles a frame.
    pub fn frame(&mut self, f: Frame) -> Next {
        match f.body {
            Some(Body::Event(event)) => {
                self.resumption.heard(event.session_seq);
                if event.r#type == messaging::MESSAGE_POSTED {
                    self.posted(&event.payload);
                } else if event.r#type == messaging::CHANNEL_HEAD_ADVANCED {
                    self.shared.counters.heads.fetch_add(1, Ordering::Relaxed);
                }
                Next::Carry
            }
            Some(Body::Reply(r)) => {
                self.replied(r);
                Next::Carry
            }
            Some(Body::Control(Control {
                action: Some(control::Action::Resync(_)),
            })) => {
                self.resumption.told_to_resync();
                Next::Carry
            }
            Some(Body::Control(Control {
                action: Some(action),
            })) if !matches!(action, control::Action::RateLimited(_)) => Next::Go(action),
            _ => Next::Carry,
        }
    }

    /// Message `message` goes out in channel `channel` (which has
    /// `subscribers` listeners) under a new key: its frame, or `None` for a
    /// channel this session doesn't have.
    pub fn send(&mut self, message: u64, channel: usize, subscribers: u32) -> Option<Vec<u8>> {
        let req = self.next_req();
        let &id = self.ids.get(&channel)?;
        self.sends += 1;
        let reply_to_id = if self.sends.is_multiple_of(REPLY_EVERY) {
            self.last_sent.get(&channel).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut text = self.shared.body(message);
        if self.sends.is_multiple_of(MENTION_EVERY) {
            text.push(' ');
            text.push_str(&messaging::mentions::user_token(self.me.as_bytes()));
        }
        let payload = messaging::SendMessage {
            channel_id: id.as_bytes().to_vec(),
            body: Some(messaging::Body { text, rich: None }),
            reply_to_id,
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        }
        .encode_to_vec();
        let key: Vec<u8> = (0..16).map(|_| fastrand::u8(..)).collect();
        let bytes = keyed(req, messaging::SEND_MESSAGE, payload.clone(), key.clone());
        self.pending.insert(
            req,
            Pending {
                message,
                channel,
                sent: Instant::now(),
                key,
                payload,
                again: false,
                refusals: 0,
            },
        );
        self.shared.sending(message, subscribers);
        Some(bytes)
    }

    /// The connection dropped: every channel must catch up before its
    /// cursor moves again. Unanswered sends stay pending, to go again.
    pub fn dropped(&mut self) {
        self.behind = self.ids.keys().copied().collect();
    }

    /// Every send still unanswered, again, with its key and payload, under
    /// new `req_id`s (step 4 of coming back).
    pub fn resend(&mut self) -> Vec<Vec<u8>> {
        let mut old: Vec<Pending> = std::mem::take(&mut self.pending).into_values().collect();
        old.sort_by_key(|p| p.message);
        old.into_iter()
            .map(|p| {
                self.recovered.resent += 1;
                self.again(p)
            })
            .collect()
    }

    /// When the next refused send may go again.
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        self.deferred.iter().map(|(due, _)| *due).min()
    }

    /// The refused sends whose wait is over, again.
    pub fn due(&mut self, now: Instant) -> Vec<Vec<u8>> {
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.deferred)
            .into_iter()
            .partition(|(due, _)| *due <= now);
        self.deferred = waiting;
        ready
            .into_iter()
            .map(|(_, p)| {
                self.recovered.retried += 1;
                self.again(p)
            })
            .collect()
    }

    /// `p` pending again under a new `req_id`; its frame.
    fn again(&mut self, p: Pending) -> Vec<u8> {
        let req = self.next_req();
        let bytes = keyed(
            req,
            messaging::SEND_MESSAGE,
            p.payload.clone(),
            p.key.clone(),
        );
        self.pending.insert(req, Pending { again: true, ..p });
        bytes
    }

    fn posted(&mut self, payload: &[u8]) {
        let Some((m, quoted)) = messaging::MessagePosted::decode(payload)
            .ok()
            .and_then(|p| Some((p.message?, p.quoted)))
        else {
            return;
        };
        if !m.reply_to_id.is_empty() && quoted.is_none_or(|q| q.id != m.reply_to_id) {
            self.shared.refused("REPLY_WITHOUT_ITS_QUOTE");
        }
        if m.body.as_ref().is_some_and(|b| b.text.contains("<@")) && m.mention_user_ids.len() != 1 {
            self.shared.refused("MENTION_NOT_KEPT");
        }
        let Some(n) = m
            .body
            .as_ref()
            .and_then(|b| self.shared.message_of(&b.text))
        else {
            return;
        };
        let Some(&channel) = Uuid::from_slice(&m.channel_id)
            .ok()
            .and_then(|id| self.numbers.get(&id))
        else {
            return;
        };
        if self.caught.contains(&(channel, m.seq)) {
            self.recovered.overlaps += 1;
            return;
        }
        self.shared.heard(self.index, n);
        self.heard.entry(channel).or_default().push(Entry {
            seq: m.seq,
            message: n,
        });
        if !self.behind.contains(&channel) {
            let c = self.cursor.entry(channel).or_default();
            *c = (*c).max(m.seq);
        }
    }

    fn replied(&mut self, r: Reply) {
        let Some(p) = self.pending.remove(&r.req_id) else {
            return;
        };
        match r.result {
            Some(reply::Result::Ok(any)) => {
                match messaging::MessageSent::decode(any.value.as_slice()) {
                    Ok(ok) => {
                        self.last_sent.insert(p.channel, ok.id.clone());
                        if !p.again {
                            self.shared.ack.record(self.index, p.sent.elapsed());
                        }
                        self.shared
                            .counters
                            .acknowledged
                            .fetch_add(1, Ordering::Relaxed);
                        self.acknowledged.push((
                            p.channel,
                            Entry {
                                seq: ok.seq,
                                message: p.message,
                            },
                        ));
                    }
                    Err(_) => self.shared.refused("MALFORMED_REPLY"),
                }
            }
            Some(reply::Result::Error(e)) => {
                let code = ErrorCode::try_from(e.code).unwrap_or(ErrorCode::Unspecified);
                if self.retry_refusals && retryable(code) {
                    let wait =
                        backoff::after(Duration::from_millis(e.retry_after_ms.into()), p.refusals);
                    let p = Pending {
                        refusals: p.refusals + 1,
                        ..p
                    };
                    self.deferred.push((Instant::now() + wait, p));
                } else {
                    self.shared.refused(code.as_str_name());
                }
            }
            None => self.shared.refused("EMPTY_REPLY"),
        }
    }

    /// Where catch-up of `channel` starts: the last seq it has everything to.
    #[must_use]
    pub fn cursor(&self, channel: usize) -> u64 {
        self.cursor.get(&channel).copied().unwrap_or(0)
    }

    /// Everything in `channel` up to `seq` is known (a history page read).
    pub fn advance(&mut self, channel: usize, seq: u64) {
        let c = self.cursor.entry(channel).or_default();
        *c = (*c).max(seq);
    }

    /// A page of `channel`'s history read while catching up: this run's
    /// messages not heard yet are delivered, each in its place by seq.
    pub fn catch_up(&mut self, channel: usize, page: &[messaging::ChatMessage]) {
        let heard = self.heard.entry(channel).or_default();
        let mut known: HashSet<u64> = heard.iter().map(|e| e.seq).collect();
        for m in page {
            let Some(n) = m
                .body
                .as_ref()
                .and_then(|b| self.shared.message_of(&b.text))
            else {
                continue;
            };
            if !known.insert(m.seq) {
                self.recovered.overlaps += 1;
                continue;
            }
            ledger::splice(
                heard,
                Entry {
                    seq: m.seq,
                    message: n,
                },
            );
            self.caught.insert((channel, m.seq));
            self.shared.caught_up(n);
            self.recovered.caught_up += 1;
        }
    }

    /// The server resumed the session: what was missed follows, in order
    /// and without a gap, so every channel's cursor follows what it hears
    /// again at once.
    pub fn resumed(&mut self) {
        self.recovered.resumed += 1;
        for channel in self.ids.keys().copied().collect::<Vec<_>>() {
            self.caught_up(channel);
        }
    }

    /// `channel` is caught up: its cursor follows what it hears again.
    pub fn caught_up(&mut self, channel: usize) {
        self.behind.remove(&channel);
        let last = self
            .heard
            .get(&channel)
            .and_then(|h| h.iter().map(|e| e.seq).max())
            .unwrap_or(0);
        self.advance(channel, last);
    }

    pub fn finish(self) -> Outcome {
        Outcome {
            receipts: self
                .ids
                .keys()
                .map(|&channel| Receipts {
                    channel,
                    entries: self.heard.get(&channel).cloned().unwrap_or_default(),
                    by_seq: self.caught.iter().any(|&(c, _)| c == channel),
                })
                .collect(),
            acknowledged: self.acknowledged,
            unanswered: (self.pending.len() + self.deferred.len()) as u64,
        }
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
