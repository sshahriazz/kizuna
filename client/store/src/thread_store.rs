//! Threads (slices 9.3, 9.4): the threads the person follows, newest
//! activity first (the threads inbox), and the threads known by their
//! root message (to open the one under a message).
//!
//! - The inbox is fetched (`conversation.fetch_followed_threads`) when
//!   first asked for, for every workspace or one, a page at a time, and its
//!   first page again on every signed-in connection not resumed.
//! - Unfollowing (the answer, or `conversation.channel_member_updated`
//!   from another device) takes a thread off the inbox at once. Following
//!   one the inbox hasn't got, or starting one, makes the inbox stale: its
//!   first page is fetched again ([`Threads::take_stale`]).
//! - A thread made (`conversation.create_thread`'s answer) or listed is
//!   known by its root message.
//! - Whether you follow the threads under the messages a page of history
//!   (or a resync's delta) carries comes with it (G107: `History.followed`,
//!   their roots; one of its summaries not listed isn't followed), kept
//!   since by the follow toggle's answer and push ([`Threads::paged`]). Posting in a known thread follows it (as
//!   the server does): the send's answer counts as following.
//! - A followed thread's news moves its row up the inbox at once: a reply
//!   (its head, pushed to its followers) and the thread's summary (pushed
//!   to the parent channel's subscribers: replies and who replied).
//! - Signing out or in forgets them.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, ChannelHead, ChannelId, CommandId, ConversationReply, FollowedThread, MessageId,
    MessagingReply, Push, Reply, Thread, ThreadFollowing, ThreadSummary, ThreadsQuery, WorkspaceId,
};

/// The threads store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Threads {
    /// The inbox, newest activity first.
    rows: Vec<FollowedThread>,
    /// Whose inbox: every workspace's (`None`) or one's.
    scope: Option<WorkspaceId>,
    loaded: bool,
    more: bool,
    /// The followed threads with new replies (the server's count).
    unread_count: u32,
    /// The fetch on its way, if any, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    /// The last fetch failed (the inbox is as it was before), and whether
    /// it asked for the next page.
    error: Option<(String, bool)>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    /// The inbox misses a thread now followed: fetch its first page again.
    stale: bool,
    /// Threads known, by their root message.
    by_root: BTreeMap<MessageId, Thread>,
    /// Whether you follow each thread a page of history carried (G107).
    marks: BTreeMap<ChannelId, bool>,
}

impl Threads {
    /// The followed threads, newest activity first.
    #[must_use]
    pub fn inbox(&self) -> &[FollowedThread] {
        &self.rows
    }

    /// The followed threads with new replies, as the server counted them.
    #[must_use]
    pub fn unread_count(&self) -> u32 {
        self.unread_count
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

    /// The next page is asked, not yet answered (not the first page asked
    /// again).
    #[must_use]
    pub fn fetching_more(&self) -> bool {
        matches!(self.fetching, Some((_, true)))
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_ref().map(|(why, _)| why.as_str())
    }

    /// The last fetch failed asking for the next page (its Try again asks
    /// for that page; otherwise for the first).
    #[must_use]
    pub fn failed_more(&self) -> bool {
        self.error.as_ref().is_some_and(|(_, next)| *next)
    }

    /// Asked for since signing in: fetched again on reconnecting.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// The thread under message `root`, if known.
    #[must_use]
    pub fn under(&self, root: MessageId) -> Option<&Thread> {
        self.by_root.get(&root)
    }

    /// The thread whose own channel is `id`, if known (by its root, or in
    /// the inbox): where a notification in a thread happened (S10).
    #[must_use]
    pub fn get(&self, id: ChannelId) -> Option<&Thread> {
        self.by_root
            .values()
            .find(|t| t.id == id)
            .or_else(|| self.rows.iter().map(|r| &r.thread).find(|t| t.id == id))
    }

    /// Whether the person follows `thread`, when known (the inbox has it,
    /// a page of history carried it, or it was made, looked up or listed
    /// since signing in).
    #[must_use]
    pub fn following(&self, thread: ChannelId) -> Option<bool> {
        if self.rows.iter().any(|r| r.thread.id == thread) {
            return Some(true);
        }
        self.marks.get(&thread).copied().or_else(|| {
            self.by_root
                .values()
                .find(|t| t.id == thread)
                .map(|t| t.following)
        })
    }

    /// A page of history or a resync's deltas: whether you follow each
    /// thread they carry a summary of (G107); true if anything changed.
    pub fn paged(&mut self, reply: &MessagingReply) -> bool {
        let before = self.marks.clone();
        match reply {
            MessagingReply::History(page) => self.mark(&page.threads, &page.followed),
            MessagingReply::Deltas(deltas) => {
                for d in &deltas.channels {
                    self.mark(&d.threads, &d.followed);
                }
            }
            _ => {}
        }
        self.marks != before
    }

    /// The threads of `summaries`, followed if their root is in `followed`.
    fn mark(&mut self, summaries: &[ThreadSummary], followed: &[MessageId]) {
        for s in summaries {
            self.marks.insert(s.thread, followed.contains(&s.root));
        }
    }

    /// The inbox's first page: for its workspace, or every one.
    #[must_use]
    pub fn first_page(&self) -> ThreadsQuery {
        ThreadsQuery {
            workspace: self.scope,
            ..ThreadsQuery::default()
        }
    }

    /// The next page's query, when there is more.
    #[must_use]
    pub fn next_page(&self) -> Option<ThreadsQuery> {
        let last = self.rows.last().filter(|_| self.more)?;
        Some(ThreadsQuery {
            before: Some((last.activity_ms, last.thread.id)),
            ..self.first_page()
        })
    }

    /// Fetch `id` went for `query`; true if loading starts to show. A
    /// first page for another workspace (or every one) starts over.
    pub fn asked(&mut self, id: CommandId, query: &ThreadsQuery) -> bool {
        self.wanted = true;
        let next = query.before.is_some();
        if !next && query.workspace != self.scope {
            self.scope = query.workspace;
            self.rows.clear();
            self.loaded = false;
            self.more = false;
        }
        self.fetching.replace((id, next)).is_none()
    }

    /// The inbox misses a thread now followed (once): the caller fetches
    /// its first page again.
    pub fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        let fetch = self.fetching.filter(|(f, _)| *f == id);
        if fetch.is_some() {
            self.fetching = None;
        }
        match (fetch, result) {
            (
                Some((_, next)),
                Ok(Reply::Conversation(ConversationReply::FollowedThreads(page))),
            ) => {
                if !next {
                    self.rows.clear();
                }
                for row in &page.threads {
                    self.rows.retain(|r| r.thread.id != row.thread.id);
                    self.rows.push(row.clone());
                    self.know(&row.thread);
                }
                self.more = page.more;
                self.unread_count = page.unread_count;
                self.loaded = true;
                self.error = None;
            }
            (Some((_, next)), Err(e)) => self.error = Some((e.message().to_owned(), next)),
            (None, Ok(Reply::Conversation(ConversationReply::Thread(thread)))) => {
                self.know(thread);
                self.followed(ThreadFollowing {
                    thread: thread.id,
                    following: thread.following,
                });
            }
            (None, Ok(Reply::Conversation(ConversationReply::ThreadFollowing(f)))) => {
                self.followed(*f);
            }
            (None, Ok(Reply::Messaging(MessagingReply::MessageSent { channel, .. })))
                if self.marks.contains_key(channel)
                    || self.by_root.values().any(|t| t.id == *channel) =>
            {
                // Posting follows (9.3), and the server sends no push for it: a thread known
                // only from a page (its mark) counts too.
                self.followed(ThreadFollowing {
                    thread: *channel,
                    following: true,
                });
            }
            _ => {}
        }
        *self != before
    }

    /// Something the server pushed; true if anything changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let before = self.clone();
        match push {
            Push::ThreadFollowing(f) => self.followed(*f),
            Push::ThreadUpdated(summary) => self.updated(summary),
            Push::ChannelHeadAdvanced(head) => self.advanced(head),
            _ => return false,
        }
        *self != before
    }

    /// A followed thread's summary: its replies, who replied, and when.
    fn updated(&mut self, s: &ThreadSummary) {
        let Some(row) = self.rows.iter_mut().find(|r| r.thread.id == s.thread) else {
            return;
        };
        row.reply_count = s.reply_count;
        row.recent_authors.clone_from(&s.recent_authors);
        row.last_reply_at_ms = row.last_reply_at_ms.max(s.last_reply_at_ms);
        row.last_message_seq = row.last_message_seq.max(s.last_message_seq);
        row.activity_ms = row.activity_ms.max(s.last_reply_at_ms);
        self.resort(s.thread);
    }

    /// A followed thread's head moved on: a reply came (its count and
    /// authors follow with the thread's summary, or the next fetch).
    fn advanced(&mut self, head: &ChannelHead) {
        let Some(row) = self
            .rows
            .iter_mut()
            .find(|r| r.thread.id == head.channel_id)
        else {
            return;
        };
        if head.last_message_seq <= row.last_message_seq {
            return;
        }
        row.last_message_seq = head.last_message_seq;
        row.last_reply_at_ms = row.last_reply_at_ms.max(head.last_message_at_ms);
        row.activity_ms = row.activity_ms.max(head.last_message_at_ms);
        self.resort(head.channel_id);
    }

    /// Moves `thread`'s row to its place, newest activity first (as the
    /// server orders the inbox: by activity, then id, both descending).
    fn resort(&mut self, thread: ChannelId) {
        let Some(at) = self.rows.iter().position(|r| r.thread.id == thread) else {
            return;
        };
        let row = self.rows.remove(at);
        let key = (row.activity_ms, row.thread.id);
        let to = self
            .rows
            .iter()
            .position(|r| (r.activity_ms, r.thread.id) < key)
            .unwrap_or(self.rows.len());
        self.rows.insert(to, row);
    }

    /// Thread `f.thread` followed or not: off the inbox, or the inbox is
    /// stale if it hasn't got it.
    fn followed(&mut self, f: ThreadFollowing) {
        for t in self.by_root.values_mut().filter(|t| t.id == f.thread) {
            t.following = f.following;
        }
        self.marks.insert(f.thread, f.following);
        let at = self.rows.iter().position(|r| r.thread.id == f.thread);
        match (f.following, at) {
            (false, Some(at)) => {
                let row = self.rows.remove(at);
                if row.unread {
                    self.unread_count = self.unread_count.saturating_sub(1);
                }
            }
            (true, None) if self.loaded => self.stale = true,
            _ => {}
        }
    }

    /// `thread`, known by its root.
    fn know(&mut self, thread: &Thread) {
        if let Some(root) = thread.root {
            self.by_root.insert(root, thread.clone());
        }
    }
}

#[cfg(test)]
mod tests;
