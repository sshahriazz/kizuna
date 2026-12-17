//! Read state (slice 8.3; C23): where the person has read each
//! conversation and its mention count (the catalog's read state store),
//! as the server last said, with this device's marks on top.
//!
//! - **Fetched** (`readstate.fetch_read_states`) when first asked for:
//!   every conversation the sidebars list, the DMs and the threads
//!   followed; again on every signed-in connection not resumed.
//! - **Marking read** shows at once (forward only; the mentions read past
//!   clear) and goes to the server within [`MARK_AFTER`], every mark made
//!   meanwhile in one `readstate.mark_read` ([`ReadStates::take_due`]).
//!   The server's answer, and the marks of other devices and the mentions
//!   it counts (`readstate.read_state_updated`), never move a position
//!   back.
//! - **The "New messages" divider** of the conversation open now sits
//!   where it was read up to when it was opened, until it is left
//!   ([`ReadStates::viewing`]).
//! - The derived values over it (`channel_unread`, the workspace's unread
//!   and mention count, the followed threads with new replies) take the
//!   heads (`Messages::head`) as their caller has them.
//! - Signing out or in forgets it all.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use kizuna_client_core::backend::readstate::limits;
use kizuna_client_core::backend::{
    BackendError, ChannelHead, ChannelId, CommandId, FollowedThread, Moment, Push, ReadMark,
    ReadState, ReadStatePush, ReadStateReply, Reply, WorkspaceId,
};

use crate::Threads;

/// How long a mark waits for others before it goes (the catalog's 1–2 s
/// coalescing).
pub const MARK_AFTER: Duration = Duration::from_secs(1);

/// The read state store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadStates {
    /// As the server last said, by conversation.
    states: HashMap<ChannelId, ReadState>,
    /// Read here past what the server said (forward only).
    local: HashMap<ChannelId, u64>,
    /// Marks not sent yet, and when they go.
    pending: BTreeMap<ChannelId, u64>,
    due: Option<Moment>,
    /// The fetch on its way.
    fetching: Option<CommandId>,
    loaded: bool,
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    /// The conversation open now, and where its divider sits (read up to
    /// there when it was opened; `None`: nothing was unread).
    viewing: Option<(ChannelId, Option<u64>)>,
}

impl ReadStates {
    /// `channel`'s state, this device's marks on top (`None`: not known,
    /// nor read here).
    #[must_use]
    pub fn get(&self, channel: ChannelId) -> Option<ReadState> {
        let local = self.local.get(&channel).copied();
        let mut state = match self.states.get(&channel) {
            Some(state) => *state,
            None => ReadState {
                channel,
                workspace: None,
                last_read_seq: local?,
                last_read_message: None,
                mention_count: 0,
                last_mention_seq: 0,
            },
        };
        if let Some(read) = local {
            state.read_to(read);
        }
        Some(state)
    }

    /// Every conversation's state known, this device's marks on top.
    pub fn all(&self) -> impl Iterator<Item = ReadState> + '_ {
        self.states.keys().filter_map(|c| self.get(*c))
    }

    /// Where `channel` is read up to (`None`: not known).
    #[must_use]
    pub fn read_seq(&self, channel: ChannelId) -> Option<u64> {
        self.get(channel).map(|s| s.last_read_seq)
    }

    /// The server has answered a fetch since signing in.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Asked, not yet answered.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Asked for since signing in: fetched again on reconnecting.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// Fetch `id` went; true if loading starts to show.
    pub fn asked(&mut self, id: CommandId) -> bool {
        self.wanted = true;
        self.fetching.replace(id).is_none()
    }

    /// `channel` read up to `seq` here, at `now`: shown at once (forward
    /// only) and sent by [`MARK_AFTER`] later. True if it moved.
    pub fn mark(&mut self, channel: ChannelId, seq: u64, now: Moment) -> bool {
        let read = self
            .read_seq(channel)
            .unwrap_or(0)
            .max(self.local_of(channel));
        if seq <= read {
            return false;
        }
        self.local.insert(channel, seq);
        let pending = self.pending.entry(channel).or_insert(seq);
        *pending = (*pending).max(seq);
        self.due.get_or_insert(now + MARK_AFTER);
        true
    }

    fn local_of(&self, channel: ChannelId) -> u64 {
        self.local.get(&channel).copied().unwrap_or(0)
    }

    /// When the marks waiting go (`None`: none waits).
    #[must_use]
    pub fn due(&self) -> Option<Moment> {
        self.due
    }

    /// The marks due by `now`, at most [`limits::MARKS_MAX`] a command:
    /// the caller sends each.
    pub fn take_due(&mut self, now: Moment) -> Vec<Vec<ReadMark>> {
        if self.due.is_none_or(|due| due > now) {
            return Vec::new();
        }
        self.due = None;
        let marks: Vec<ReadMark> = std::mem::take(&mut self.pending)
            .into_iter()
            .map(|(channel, seq)| ReadMark { channel, seq })
            .collect();
        marks
            .chunks(limits::MARKS_MAX)
            .map(<[ReadMark]>::to_vec)
            .collect()
    }

    /// Conversation `open` shows now (`None`: none), its newest message at
    /// `head` (the seq): its divider is placed once, where it is read up
    /// to now if anything after is unread; the last one's goes. True if
    /// that changed.
    pub fn viewing(&mut self, open: Option<ChannelId>, head: Option<u64>) -> bool {
        if open == self.viewing.map(|(c, _)| c) {
            return false;
        }
        self.viewing = open.map(|channel| {
            let read = self.read_seq(channel);
            let marker = read.filter(|r| head.is_some_and(|h| h > *r));
            (channel, marker)
        });
        true
    }

    /// The catalog's `new_messages_marker`: in the conversation open now,
    /// the "New messages" divider sits above its first message after this
    /// seq (where it was read up to when opened); `None` for any other
    /// conversation, or when nothing was unread.
    #[must_use]
    pub fn new_messages_marker(&self, channel: ChannelId) -> Option<u64> {
        self.viewing
            .filter(|(open, _)| *open == channel)
            .and_then(|(_, marker)| marker)
    }

    /// Forgets it all (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        let fetch = self.fetching == Some(id);
        if fetch {
            self.fetching = None;
        }
        match result {
            Ok(Reply::ReadState(ReadStateReply::ReadStates(states))) if fetch => {
                self.states = states.iter().map(|s| (s.channel, *s)).collect();
                self.forget_confirmed();
                self.loaded = true;
                self.error = None;
            }
            Ok(Reply::ReadState(ReadStateReply::Marked(moved))) => self.merge(moved),
            Err(e) if fetch => self.error = Some(e.message().to_owned()),
            _ => {}
        }
        *self != before
    }

    /// Something the server pushed; true if anything changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::ReadState(ReadStatePush::ReadStates(states)) = push else {
            return false;
        };
        let before = self.clone();
        self.merge(states);
        *self != before
    }

    /// The server's states: its counts, and its positions where further.
    fn merge(&mut self, states: &[ReadState]) {
        for s in states {
            let kept = match self.states.get(&s.channel) {
                Some(old) if old.last_read_seq > s.last_read_seq => ReadState {
                    workspace: s.workspace.or(old.workspace),
                    last_read_seq: old.last_read_seq,
                    last_read_message: old.last_read_message,
                    ..*s
                },
                Some(old) => ReadState {
                    workspace: s.workspace.or(old.workspace),
                    ..*s
                },
                None => *s,
            };
            self.states.insert(s.channel, kept);
        }
        self.forget_confirmed();
    }

    /// This device's marks the server has caught up with.
    fn forget_confirmed(&mut self) {
        let states = &self.states;
        self.local
            .retain(|c, read| states.get(c).is_none_or(|s| s.last_read_seq < *read));
    }

    /// The catalog's `channel_unread`: `channel`'s newest message (its
    /// `head`) is past where it is read up to. Not known yet: not unread.
    #[must_use]
    pub fn channel_unread(&self, channel: ChannelId, head: Option<&ChannelHead>) -> bool {
        match (self.read_seq(channel), head) {
            (Some(read), Some(head)) => head.last_message_seq > read,
            _ => false,
        }
    }

    /// The catalog's `channel_mention_count`: the mentions of the person
    /// waiting in `channel`.
    #[must_use]
    pub fn channel_mention_count(&self, channel: ChannelId) -> u32 {
        self.get(channel).map_or(0, |s| s.mention_count)
    }

    /// The catalog's `workspace_unread`: one of `workspace`'s
    /// conversations that `counts` (its channels, not muted: the caller's
    /// say) has a newest message (`newest`: its head's seq) past where it
    /// is read up to.
    #[must_use]
    pub fn workspace_unread(
        &self,
        workspace: WorkspaceId,
        counts: impl Fn(ChannelId) -> bool,
        newest: impl Fn(ChannelId) -> Option<u64>,
    ) -> bool {
        self.all()
            .filter(|s| s.workspace == Some(workspace) && counts(s.channel))
            .any(|s| newest(s.channel).is_some_and(|head| head > s.last_read_seq))
    }

    /// The catalog's `workspace_mention_count`: the mentions waiting in
    /// `workspace`'s channels and their threads (DMs are in none).
    #[must_use]
    pub fn workspace_mention_count(&self, workspace: WorkspaceId) -> u32 {
        self.all()
            .filter(|s| s.workspace == Some(workspace))
            .fold(0, |n, s| n.saturating_add(s.mention_count))
    }

    /// The catalog's `followed_threads_unread_count`: the threads followed
    /// with new replies, as the server counted them (`threads`), each
    /// listed one then read here, or with a newer reply (`newest`: its
    /// head's seq), counted again.
    #[must_use]
    pub fn followed_threads_unread_count(
        &self,
        threads: &Threads,
        newest: impl Fn(ChannelId) -> Option<u64>,
    ) -> u32 {
        let mut n = i64::from(threads.unread_count());
        for row in threads.inbox() {
            match (row.unread, self.followed_thread_unread(row, &newest)) {
                (true, false) => n -= 1,
                (false, true) => n += 1,
                _ => {}
            }
        }
        u32::try_from(n.max(0)).unwrap_or(u32::MAX)
    }

    /// Whether the threads inbox's `row` has new replies: its newest reply
    /// (the row's, or its head's if newer: `newest`) past where it is read
    /// up to (the row's, or read here since).
    #[must_use]
    pub fn followed_thread_unread(
        &self,
        row: &FollowedThread,
        newest: impl Fn(ChannelId) -> Option<u64>,
    ) -> bool {
        let id = row.thread.id;
        let head = newest(id).map_or(row.last_message_seq, |h| h.max(row.last_message_seq));
        let read = self
            .read_seq(id)
            .map_or(row.last_read_seq, |r| r.max(row.last_read_seq))
            .max(self.local_of(id));
        head > read
    }
}

#[cfg(test)]
mod tests;
