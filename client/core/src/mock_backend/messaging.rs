//! Messages: where the mock person may read and post (a workspace's
//! channels, their DMs, threads and forum posts), subscribing, each
//! channel's log and seqs, and its history pages.
//!
//! A channel's seqs count its messages and the changes to them (edits,
//! deletes, reactions, pins: C22), as the server's do: a message's seq is
//! its place, with gaps where changes went.

use super::MockBackend;
use super::directory::{forbidden, invalid, may_post, sees};
use crate::backend::{
    ApiError, Channel, ChannelHead, ChannelId, ChannelKind, ChatMessage, ErrorCode, History,
    HistoryAnchor, Id, MessageId, MessageKind, MessagingReply, PersonId, Thread, ThreadSummary,
    Workspace, WorkspaceId, messages,
};
use crate::mock::{ME_ID, nth, person_id};

/// Where messages go, as the mock knows it.
#[derive(Debug, Clone)]
pub(super) struct Place {
    /// `None` for a DM (and its threads).
    pub(super) workspace: Option<WorkspaceId>,
    /// The mock person may post there.
    pub(super) may_post: bool,
    /// They manage it (an Admin of its workspace): pins, others' deletes,
    /// held messages, no slow mode.
    pub(super) manages: bool,
    /// Slow mode (a thread follows its channel's).
    pub(super) slowmode_seconds: u32,
    /// A forum: it takes new posts only.
    pub(super) forum: bool,
    /// A thread, or a forum's post: which.
    pub(super) thread: Option<Thread>,
}

impl MockBackend {
    /// The mock person is an Admin of `w`: its owner, or given the role
    /// ([`MockBackend::make_admin`]; messaging's checks see it).
    pub(super) fn admin_of(&self, w: &Workspace) -> bool {
        self.manages_now(w, ME_ID)
    }

    /// A channel the mock person can see, with its workspace and whether
    /// they may post in it.
    pub(super) fn visible(&self, channel: ChannelId) -> Option<(&Workspace, &Channel, bool)> {
        self.workspaces.iter().find_map(|w| {
            let (c, posters) = self
                .channels
                .get(&w.id)?
                .channels
                .iter()
                .find(|(c, _)| c.id == channel)?;
            let admin = self.admin_of(w);
            let posts = may_post(admin, *posters) || c.created_by == Some(ME_ID);
            sees(admin, *posters).then_some((w, c, posts))
        })
    }

    /// Where `channel` is, if the mock person can see it: a workspace's
    /// channel, one of their DMs, or a thread or post of one of those.
    pub(super) fn place(&self, channel: ChannelId) -> Option<Place> {
        if let Some((w, c, may_post)) = self.visible(channel) {
            return Some(Place {
                workspace: Some(w.id),
                may_post,
                manages: self.admin_of(w),
                slowmode_seconds: c.slowmode_seconds,
                forum: c.kind == ChannelKind::Forum,
                thread: None,
            });
        }
        if self.talk.dms.iter().any(|d| d.channel == channel) {
            return Some(Place {
                workspace: None,
                may_post: true,
                manages: false,
                slowmode_seconds: 0,
                forum: false,
                thread: None,
            });
        }
        let thread = self
            .talk
            .threads
            .iter()
            .chain(
                self.talk
                    .forums
                    .values()
                    .flat_map(|f| f.posts.iter().map(|p| &p.thread)),
            )
            .find(|t| t.id == channel)?
            .clone();
        let parent = self.place(thread.channel)?;
        Some(Place {
            forum: false,
            thread: Some(thread),
            ..parent
        })
    }

    /// Receives `channels` from now on: those the mock person can see, in
    /// the order asked, each once (as the server: the limit counts what
    /// was asked).
    pub(super) fn subscribe(&mut self, channels: &[ChannelId]) -> Result<MessagingReply, ApiError> {
        if channels.len() > messages::SUBSCRIBE_MAX {
            return Err(invalid(messages::TOO_MANY_CHANNELS));
        }
        let mut once: Vec<ChannelId> = Vec::with_capacity(channels.len());
        for c in channels {
            if !once.contains(c) {
                once.push(*c);
            }
        }
        let (seen, refused): (Vec<ChannelId>, Vec<ChannelId>) =
            once.into_iter().partition(|c| self.place(*c).is_some());
        self.subscribed.clone_from(&seen);
        Ok(MessagingReply::Subscribed {
            channels: seen,
            refused,
        })
    }

    /// `channel`'s messages, oldest first (made with its starting history
    /// the first time they're needed).
    pub(super) fn log(&mut self, channel: ChannelId) -> &mut Vec<ChatMessage> {
        let (n, now_ms) = (self.history, self.now_ms);
        self.log
            .entry(channel)
            .or_insert_with(|| seeded(channel, n, now_ms, &mut self.rng))
    }

    /// `channel`'s last seq: its newest message's or change's.
    pub(super) fn last_seq(&mut self, channel: ChannelId) -> u64 {
        let newest = self.log(channel).last().map_or(0, |m| m.seq);
        self.kept
            .heads
            .get(&channel)
            .copied()
            .unwrap_or(0)
            .max(newest)
    }

    /// Takes `channel`'s next seq, for a message or a change.
    pub(super) fn next_seq(&mut self, channel: ChannelId) -> u64 {
        let seq = self.last_seq(channel) + 1;
        self.kept.heads.insert(channel, seq);
        seq
    }

    /// `channel`'s head now, in `workspace` (`None`: a DM's).
    pub(super) fn head(
        &mut self,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
    ) -> ChannelHead {
        let last_seq = self.last_seq(channel);
        let pin_count = self
            .kept
            .pins
            .get(&channel)
            .map_or(0, |p| u32::try_from(p.len()).unwrap_or(u32::MAX));
        let newest = self.log(channel).last();
        ChannelHead {
            workspace_id: workspace,
            channel_id: channel,
            last_seq,
            last_message_seq: newest.map_or(0, |m| m.seq),
            last_message_id: newest.map(|m| m.id),
            last_message_at_ms: newest.map_or(0, |m| m.created_at_ms),
            pin_count,
        }
    }

    /// Adds a message by `author` to `channel`'s, the next in order.
    pub(super) fn write(
        &mut self,
        channel: ChannelId,
        author: PersonId,
        kind: MessageKind,
    ) -> ChatMessage {
        let id = new_id(&mut self.rng);
        let created_at_ms = self.now_ms;
        let seq = self.next_seq(channel);
        let message = ChatMessage::new(channel, id, seq, author, kind, created_at_ms);
        self.log(channel).push(message.clone());
        message
    }

    /// Message `id` of `channel` as it is now.
    pub(super) fn message(&mut self, channel: ChannelId, id: MessageId) -> Option<ChatMessage> {
        self.log(channel).iter().find(|m| m.id == id).cloned()
    }

    /// Changes message `id` of `channel` in place; it as it is now, or
    /// `None` if there is none.
    pub(super) fn amend(
        &mut self,
        channel: ChannelId,
        id: MessageId,
        change: impl FnOnce(&mut ChatMessage),
    ) -> Option<ChatMessage> {
        let m = self.log(channel).iter_mut().find(|m| m.id == id)?;
        change(m);
        Some(m.clone())
    }

    /// The originals `list`'s replies quote that aren't in it, each once.
    pub(super) fn quotes(&mut self, channel: ChannelId, list: &[ChatMessage]) -> Vec<ChatMessage> {
        let mut out: Vec<ChatMessage> = Vec::new();
        for original in list.iter().filter_map(|m| m.reply_to) {
            let have = list.iter().chain(&out).any(|m| m.id == original);
            if !have && let Some(m) = self.message(channel, original) {
                out.push(m);
            }
        }
        out
    }

    /// The summaries of the threads under `list`'s messages.
    pub(super) fn summaries(&self, list: &[ChatMessage]) -> Vec<ThreadSummary> {
        list.iter()
            .filter_map(|m| m.thread)
            .filter_map(|t| self.kept.summaries.get(&t).cloned())
            .collect()
    }

    /// A page of `channel`'s messages, as the server reads them.
    pub(super) fn fetch_history(
        &mut self,
        channel: ChannelId,
        anchor: &HistoryAnchor,
        limit: u32,
    ) -> Result<MessagingReply, ApiError> {
        if self.place(channel).is_none() {
            return Err(forbidden(messages::CANNOT_READ));
        }
        let max = messages::HISTORY_PAGE_MAX;
        let limit = if limit == 0 { max } else { limit.min(max) } as usize;
        let last_seq = self.last_seq(channel);
        let log = self.log(channel);
        let len = log.len();
        let around = |at: usize| {
            let end = (at.saturating_sub(limit / 2) + limit).min(len);
            (end.saturating_sub(limit), end)
        };
        let gone = || ApiError::new(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE);
        if len == 0 && !matches!(anchor, HistoryAnchor::AroundId(_)) {
            // Nothing yet: an empty page, whatever the anchor (a message
            // id is looked for first, so that one isn't found).
            return Ok(MessagingReply::History(History {
                messages: Vec::new(),
                more_before: false,
                more_after: false,
                last_seq,
                quoted: Vec::new(),
                threads: Vec::new(),
                saved: Vec::new(),
                followed: Vec::new(),
            }));
        }
        let (lo, hi) = match anchor {
            HistoryAnchor::Latest => (len.saturating_sub(limit), len),
            HistoryAnchor::Before(seq) => {
                let end = log.partition_point(|m| m.seq < *seq);
                (end.saturating_sub(limit), end)
            }
            HistoryAnchor::After(seq) => {
                let start = log.partition_point(|m| m.seq <= *seq);
                (start, (start + limit).min(len))
            }
            // As the server: a seq past either end (or in a gap a change
            // left) is the nearest message after it, or the last.
            HistoryAnchor::AroundSeq(seq) => around(
                log.partition_point(|m| m.seq < *seq)
                    .min(len.saturating_sub(1)),
            ),
            HistoryAnchor::AroundId(id) => {
                around(log.iter().position(|m| m.id == *id).ok_or_else(gone)?)
            }
        };
        // lo ≤ hi ≤ len by construction; empty if that ever broke.
        let page = log.get(lo..hi).unwrap_or_default().to_vec();
        let page = self.with_send_keys(page);
        let quoted = self.quotes(channel, &page);
        let threads = self.summaries(&page);
        let saved = self.saved_among(&page);
        let followed = self.followed_among(&page);
        Ok(MessagingReply::History(History {
            messages: page,
            more_before: lo > 0,
            more_after: hi < len,
            last_seq,
            quoted,
            threads,
            saved,
            followed,
        }))
    }
}

/// What the mock people say in a channel's starting history.
const SAID: [&str; 8] = [
    "Morning! Picking up the release notes today.",
    "The build is green again; it was the cache.",
    "Can someone look at the new invite screen before lunch?",
    "Looks right to me. Ship it.",
    "I moved the standup to 10:30 so the late folks can join.",
    "Reminder: the dev server restarts at six.",
    "Thanks, that fixed it.",
    "Does anyone have the notes from Tuesday's call?",
];

/// `n` messages in `channel` by the mock people, seven minutes apart, the
/// last a minute before `now_ms`; their ids drawn from `rng`.
fn seeded(channel: ChannelId, n: u64, now_ms: i64, rng: &mut fastrand::Rng) -> Vec<ChatMessage> {
    const STEP: i64 = 7 * 60_000;
    let people = &crate::mock::PEOPLE[..6];
    (1..=n)
        .map(|seq| {
            let i = usize::try_from(seq).unwrap_or(0);
            let back = i64::try_from(n - seq).unwrap_or(i64::MAX / STEP);
            ChatMessage::new(
                channel,
                new_id(rng),
                seq,
                // `nth` is `None` only for an empty list (these are fixed).
                person_id(nth(people, i).map_or(crate::mock::ME, |p| p.id)),
                MessageKind::Text(nth(&SAID, i * 5).unwrap_or_default().into()),
                now_ms - 60_000 - back * STEP,
            )
        })
        .collect()
}

/// A new id for something the mock makes, drawn from `rng` (two draws,
/// the first the high half).
pub(super) fn new_id<T>(rng: &mut fastrand::Rng) -> Id<T> {
    let (a, b) = (rng.u64(..), rng.u64(..));
    Id::from_u128((u128::from(a) << 64) | u128::from(b))
}
