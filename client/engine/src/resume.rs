//! How a signed-in connection catches up (slice 2.4, O1; docs/02 §9.2),
//! and gaps in a channel's messages.
//!
//! - **Resumed** (`Welcome.resumed`): the server kept this connection's
//!   session through the blip and replays every event missed right after
//!   the welcome; subscriptions and whose presence is watched stand, and
//!   commands unanswered go again with their keys. Nothing is fetched
//!   again: only windows still without their newest page ask for it.
//!   Unless a fetch failed since the last catch-up (a store, or a window,
//!   shows the failure): pushes don't repair that, so the welcome catches
//!   up in full, as a resync.
//! - **Resynced** (`Welcome.resync`: resuming failed; the server's
//!   `Control.Resync`; pushes left out on their way, C11): from the
//!   server's state again (`catch_up`): the lists, the subscriptions, and
//!   one round trip of deltas for every channel
//!   (`messaging.fetch_channel_deltas`). Pushes left out while the
//!   connection was down are owed: the next welcome resyncs even if it
//!   resumed.
//! - **New** (the first connection, or a new sign-in): the same catch-up.
//!   The first welcome after a sign-in always catches up, even resumed:
//!   the connection keeps its session when the token didn't change, but
//!   the engine forgot everything it held.
//! - **Gaps:** a channel's events can arrive out of order, so a hole in a
//!   window's run (or its newest message not arrived) isn't a loss yet.
//!   A hole is noted when it shows: an event past it, a head pushed, or
//!   the heartbeat's heads (how far each subscribed channel is, so a lost
//!   last event shows too); one still open [`GAP_GRACE`] later is lost:
//!   one `fetch_channel_deltas` asks for just those channels.
//! - **Alerts replayed** (`readstate.alert`): kept in the replay, so a
//!   blip never loses a DM's or a mention's notification; but a resumed
//!   welcome's are held until its replay is all in (`Event::Replayed`:
//!   the welcome names the seq it ends at), however many polls it takes,
//!   then dropped if their message is read by then (read on another
//!   device meanwhile: its read state is replayed too). A drop or another
//!   welcome first lets them go the same way; a sign-out forgets them.
//!
//! [`Engine::last_sync`] says which of resumed or resynced happened last
//! ([`Topic::Connection`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kizuna_client_core::backend::{
    Alert, BackendError, ChannelId, Command, CommandId, ErrorCode, Moment, Refusal, Reply,
    ServerCode, SessionStart,
};

use crate::retry::Kind;
use crate::{Engine, Notice, Topic, kinds, requests};

/// How long a gap may stay open before it is lost. A late event usually
/// arrives within milliseconds; under database load it can miss this
/// (a send awaits its lookups before it publishes). Then the cost is one
/// extra fill, and the late push is deduped.
pub const GAP_GRACE: Duration = Duration::from_secs(2);

/// How the connection last caught up after a blip (the catalog's
/// `ConnectionStatus`: last sync kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncKind {
    /// The session came back: what was missed was replayed.
    Resumed,
    /// Everything was asked for again (one round trip for the channels).
    Resynced,
}

/// The engine's part in resuming and resyncing.
#[derive(Debug, Default)]
pub(crate) struct Syncing {
    last: Option<SyncKind>,
    /// Pushes were left out while not connected: the next welcome
    /// resyncs, resumed or not.
    owed: bool,
    /// A fetch failed since the last catch-up: the next welcome catches
    /// up in full, resumed or not.
    failed: bool,
    /// Signed in anew: the next welcome catches up as a first connection
    /// does, resumed or not.
    anew: bool,
    /// Channels with a gap, with when it first showed.
    gaps: BTreeMap<ChannelId, Moment>,
    /// A resumed welcome's replay is on its way: its alerts wait here.
    held: Option<Vec<Alert>>,
}

impl Engine {
    /// How the connection last caught up after a blip (`None`: it hasn't
    /// yet, since signing in); [`Topic::Connection`].
    #[must_use]
    pub fn last_sync(&self) -> Option<SyncKind> {
        self.sync.last
    }

    /// A signed-in connection opened, its session `start`ed as the server
    /// said.
    pub(crate) fn catch_up_after(&mut self, start: SessionStart, now: Moment) {
        if start == SessionStart::Resumed {
            self.sync.held = Some(Vec::new());
        }
        let owed = std::mem::take(&mut self.sync.owed);
        let failed = std::mem::take(&mut self.sync.failed);
        let anew = std::mem::take(&mut self.sync.anew);
        let kind = match start {
            // Everything was forgotten at the sign-in: a first connection.
            _ if anew => {
                self.catch_up(now);
                None
            }
            SessionStart::Resumed if !owed && !failed => {
                // Replayed, and what this session had stands. Pages on
                // their way go again with the connection's other commands.
                self.messages.reconnected();
                Some(SyncKind::Resumed)
            }
            SessionStart::New => {
                self.catch_up(now);
                None
            }
            SessionStart::Resumed | SessionStart::Resync => {
                self.catch_up(now);
                Some(SyncKind::Resynced)
            }
        };
        // The catch-up's deltas bring every channel; a resumed session's
        // replay may close a gap: the next heartbeat says what is left.
        self.sync.gaps.clear();
        self.synced(kind);
    }

    /// Pushes were left out (C11: this app fell behind its connection, or
    /// the server's queue for it overflowed): from the server's state
    /// again, as a new connection does. Only signed in: signed out there
    /// is nothing to fetch. While down, the next welcome does it, even if
    /// it resumed.
    pub(crate) fn resynced(&mut self, now: Moment) {
        let signed_in = self
            .server
            .as_ref()
            .is_some_and(|s| s.principal_id.is_some());
        if !signed_in {
            return;
        }
        if self.status.is_connected() {
            self.catch_up(now);
            self.sync.failed = false;
            self.sync.gaps.clear();
            self.synced(Some(SyncKind::Resynced));
        } else {
            self.sync.owed = true;
        }
    }

    /// Command `id`'s last answer, `result`: a fetch that failed for a
    /// while ([`passing`]) leaves its store (or window) showing the
    /// failure, which a resumed session's replay doesn't repair; the next
    /// welcome catches up in full. A failure that will stand (not allowed,
    /// not found, invalid, an answer not understood, a code this build
    /// doesn't know) doesn't count: the catch-up would get it again, on
    /// every welcome. Nor do pings and fetches already forgotten.
    pub(crate) fn note_failed_fetch(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) {
        if !result.as_ref().is_err_and(passing) {
            return;
        }
        let fetch = self
            .retrying
            .command(id)
            .is_some_and(|c| !matches!(c, Command::Ping) && kinds::kind(c) == Kind::ReadOnly);
        if fetch {
            self.sync.failed = true;
        }
    }

    /// The heartbeat's heads: windows learn how far each channel is, and
    /// a gap a head shows is noted (from now, if not already).
    pub(crate) fn heads(&mut self, heads: &[(ChannelId, u64)], now: Moment) {
        for channel in self.messages.heartbeat(heads) {
            self.sync.gaps.entry(channel).or_insert(now);
        }
    }

    /// Gaps are noted as they show (an event past a hole, a head pushed)
    /// and forgotten once closed; those still open [`GAP_GRACE`] after
    /// they showed are lost: one request for just those channels. Only
    /// while live, signed in and connected.
    pub(crate) fn fill_gaps(&mut self, now: Moment) {
        if !self.gaps_checked() {
            return;
        }
        let open: BTreeSet<ChannelId> = self.messages.gaps();
        self.sync.gaps.retain(|channel, _| open.contains(channel));
        for channel in open {
            self.sync.gaps.entry(channel).or_insert(now);
        }
        let lost: Vec<ChannelId> = self
            .sync
            .gaps
            .iter()
            .filter(|(_, since)| **since + GAP_GRACE <= now)
            .map(|(channel, _)| *channel)
            .collect();
        let cursors = self.messages.gap_cursors(&lost);
        if cursors.is_empty() {
            return;
        }
        for cursor in &cursors {
            self.sync.gaps.remove(&cursor.channel);
        }
        let id = self.send(requests::channel_deltas(cursors.clone()), now);
        self.messages.asked_fill(id, &cursors);
    }

    /// When a gap noted is lost, if it is still open then.
    pub(crate) fn next_gap_check(&self) -> Option<Moment> {
        if !self.gaps_checked() {
            return None;
        }
        self.sync
            .gaps
            .values()
            .min()
            .map(|since| *since + GAP_GRACE)
    }

    /// `alert` came: a notice now, or once the resumed welcome's replay is
    /// all in ([`Engine::release_held_alerts`]).
    pub(crate) fn alerted(&mut self, alert: &Alert) {
        match &mut self.sync.held {
            Some(held) => held.push(alert.clone()),
            None => self.notices.push(Notice::Alerted(Box::new(alert.clone()))),
        }
    }

    /// The replay is all in, or cut short (the connection dropped,
    /// another welcome came): the alerts it held become notices, but
    /// those whose message is read by now.
    pub(crate) fn release_held_alerts(&mut self) {
        let Some(held) = self.sync.held.take() else {
            return;
        };
        for alert in held {
            let read = alert.seq > 0
                && alert
                    .channel
                    .and_then(|c| self.read_states.read_seq(c))
                    .is_some_and(|read| read >= alert.seq);
            if !read {
                self.notices.push(Notice::Alerted(Box::new(alert)));
            }
        }
    }

    /// A resumed session's replay isn't all in: what was missed is still
    /// coming.
    pub(crate) fn replaying(&self) -> bool {
        self.sync.held.is_some()
    }

    /// Forgets how the last person's connection caught up; the next
    /// welcome catches up in full, even resumed (a sign-in with the token
    /// the connection holds keeps its session).
    pub(crate) fn forget_sync(&mut self) {
        let had = self.sync.last.is_some();
        self.sync = Syncing {
            anew: true,
            ..Syncing::default()
        };
        if had {
            self.topics.mark(Topic::Connection);
        }
    }

    /// Gaps are asked for: live, signed in and connected (down, the next
    /// connection catches up anyway).
    fn gaps_checked(&self) -> bool {
        self.signed_in_live() && self.status.is_connected()
    }

    fn synced(&mut self, kind: Option<SyncKind>) {
        if self.sync.last != kind {
            self.sync.last = kind;
            self.topics.mark(Topic::Connection);
        }
    }
}

/// A failure that may pass if tried again: the server busy, down or at
/// fault, too fast, or the connection gone.
fn passing(error: &BackendError) -> bool {
    match error {
        BackendError::Api(api) => matches!(
            api.code,
            ServerCode::Known(
                ErrorCode::Unavailable | ErrorCode::RateLimited | ErrorCode::Internal
            )
        ),
        BackendError::Refused(refusal) => matches!(refusal, Refusal::NotConnected),
        BackendError::NotUnderstood => false,
    }
}
