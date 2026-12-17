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
//! - Signing out or in forgets them.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ConversationReply, FollowedThread, MessageId, Push, Reply,
    Thread, ThreadFollowing, ThreadsQuery, WorkspaceId,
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
    /// The last fetch failed (the inbox is as it was before).
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    /// The inbox misses a thread now followed: fetch its first page again.
    stale: bool,
    /// Threads known, by their root message.
    by_root: BTreeMap<MessageId, Thread>,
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
            (Some(_), Err(e)) => self.error = Some(e.message().to_owned()),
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
            _ => {}
        }
        *self != before
    }

    /// Something the server pushed; true if anything changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::ThreadFollowing(f) = push else {
            return false;
        };
        let before = self.clone();
        self.followed(*f);
        *self != before
    }

    /// Thread `f.thread` followed or not: off the inbox, or the inbox is
    /// stale if it hasn't got it.
    fn followed(&mut self, f: ThreadFollowing) {
        for t in self.by_root.values_mut().filter(|t| t.id == f.thread) {
            t.following = f.following;
        }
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
mod tests {
    use kizuna_client_core::backend::{ApiError, ErrorCode, FollowedThreads};

    use super::*;
    use crate::test_id as id;

    fn thread(name: &str) -> Thread {
        Thread {
            id: id(name),
            channel: id("general"),
            root: Some(id(&format!("root-{name}"))),
            workspace: Some(id("w")),
            created_by: None,
            created_at_ms: 1,
            following: true,
        }
    }

    fn row(name: &str, activity_ms: i64, unread: bool) -> FollowedThread {
        FollowedThread {
            thread: thread(name),
            reply_count: 1,
            last_reply_at_ms: activity_ms,
            recent_authors: Vec::new(),
            last_message_seq: 2,
            last_read_seq: 1,
            unread,
            activity_ms,
            root: None,
        }
    }

    fn page(threads: Vec<FollowedThread>, more: bool, unread: u32) -> Result<Reply, BackendError> {
        Ok(Reply::Conversation(ConversationReply::FollowedThreads(
            FollowedThreads {
                threads,
                more,
                unread_count: unread,
            },
        )))
    }

    fn ids(t: &Threads) -> Vec<kizuna_client_core::backend::ChannelId> {
        t.inbox().iter().map(|r| r.thread.id).collect()
    }

    #[test]
    fn the_inbox_pages_and_unfollowing_takes_a_thread_off() {
        let mut t = Threads::default();
        let all = ThreadsQuery::default();
        assert!(t.asked(1, &all));
        assert!(t.replied(1, &page(vec![row("a", 30, true)], true, 2)));
        let next = t.next_page().expect("more");
        assert_eq!(next.before, Some((30, id("a"))));
        t.asked(2, &next);
        t.replied(2, &page(vec![row("b", 20, false)], false, 2));
        assert_eq!(ids(&t), [id("a"), id("b")]);
        assert_eq!((t.unread_count(), t.next_page()), (2, None));
        assert_eq!(t.under(id("root-a")).map(|x| x.id), Some(id("a")));
        // Known by its own channel too (where a notification happened).
        assert_eq!(t.get(id("b")).map(|x| x.channel), Some(id("general")));
        assert_eq!(t.get(id("general")), None, "a channel isn't a thread");

        // Unfollowed on another device: off, one fewer unread.
        let off = ThreadFollowing {
            thread: id("a"),
            following: false,
        };
        assert!(t.pushed(&Push::ThreadFollowing(off)));
        assert!(!t.pushed(&Push::ThreadFollowing(off)), "the same");
        assert_eq!((ids(&t), t.unread_count()), (vec![id("b")], 1));
        assert_eq!(t.under(id("root-a")).map(|x| x.following), Some(false));
        assert!(!t.take_stale());
        // Followed again: the inbox hasn't got it.
        let on = Ok(Reply::Conversation(ConversationReply::ThreadFollowing(
            ThreadFollowing {
                following: true,
                ..off
            },
        )));
        assert!(t.replied(3, &on));
        assert!(t.take_stale());
        assert!(!t.take_stale(), "once");

        // One workspace's inbox starts over; a failure keeps it.
        let one = ThreadsQuery {
            workspace: Some(id("w")),
            ..ThreadsQuery::default()
        };
        t.asked(4, &one);
        assert!(!t.loaded() && t.inbox().is_empty());
        let down: Result<Reply, BackendError> =
            Err(ApiError::new(ErrorCode::Unavailable, "down").into());
        assert!(t.replied(4, &down));
        assert_eq!(t.error(), Some("down"));
        assert_eq!(t.first_page(), one);
        t.clear();
        assert!(!t.wanted());
    }

    #[test]
    fn a_thread_made_is_known_by_its_root() {
        let mut t = Threads::default();
        let made = Ok(Reply::Conversation(ConversationReply::Thread(thread("c"))));
        assert!(t.replied(1, &made));
        assert!(!t.take_stale(), "no inbox to miss it");
        assert_eq!(t.under(id("root-c")), Some(&thread("c")));
        t.asked(2, &ThreadsQuery::default());
        t.replied(2, &page(Vec::new(), false, 0));
        let again = Ok(Reply::Conversation(ConversationReply::Thread(thread("d"))));
        t.replied(3, &again);
        assert!(t.take_stale(), "the inbox misses it");
    }
}
