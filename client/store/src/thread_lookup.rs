//! Threads looked up by their own channel (S10): a notification or an alert
//! in a thread the person hasn't opened or listed yet loses its place (its
//! parent channel, its workspace) until the thread is known.
//!
//! The contract has no lookup of one thread, so a thread wanted is looked
//! for in the followed threads' first page of its workspace (and the DMs',
//! `conversation.fetch_followed_threads`), as people are asked for: wanted,
//! asked once (one request per workspace, however many threads), and those
//! the answer doesn't list are not asked for again until the next
//! signed-in connection. The threads found are kept here (the threads
//! inbox itself is left as it is).

use std::collections::{BTreeMap, BTreeSet};

use kizuna_client_core::backend::conversation::limits::FOLLOWED_PAGE_MAX;
use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ConversationReply, Reply, Thread, ThreadFollowing,
    ThreadsQuery, WorkspaceId,
};

/// The threads looked up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadLookups {
    /// To ask for, by the workspace they are in (`None`: a DM's).
    wanted: BTreeMap<Option<WorkspaceId>, BTreeSet<ChannelId>>,
    /// Asked for: each request's threads.
    asking: BTreeMap<CommandId, BTreeSet<ChannelId>>,
    /// Not listed when asked for: not asked for again.
    unknown: BTreeSet<ChannelId>,
    /// Found, by their own channel.
    found: BTreeMap<ChannelId, Thread>,
}

impl ThreadLookups {
    /// Thread `channel` (of `workspace`) is wanted: asked for unless on
    /// its way, or not found before.
    pub fn want(&mut self, workspace: Option<WorkspaceId>, channel: ChannelId) {
        if self.unknown.contains(&channel) || self.pending(channel) {
            return;
        }
        self.wanted.entry(workspace).or_default().insert(channel);
    }

    /// Thread `f.thread` followed or not (the toggle's answer, or its push
    /// from another device): a found one says so; true if it changed.
    pub fn followed(&mut self, f: ThreadFollowing) -> bool {
        match self.found.get_mut(&f.thread) {
            Some(t) if t.following != f.following => {
                t.following = f.following;
                true
            }
            _ => false,
        }
    }

    /// Thread `channel`, if a lookup found it.
    #[must_use]
    pub fn get(&self, channel: ChannelId) -> Option<&Thread> {
        self.found.get(&channel)
    }

    /// Thread `channel` is wanted, or being asked for.
    #[must_use]
    pub fn pending(&self, channel: ChannelId) -> bool {
        self.wanted.values().any(|w| w.contains(&channel))
            || self.asking.values().any(|a| a.contains(&channel))
    }

    /// What to ask for now: a first page of followed threads per workspace,
    /// and the threads each looks for.
    pub fn take(&mut self) -> Vec<(ThreadsQuery, BTreeSet<ChannelId>)> {
        std::mem::take(&mut self.wanted)
            .into_iter()
            .map(|(workspace, channels)| {
                let query = ThreadsQuery {
                    workspace,
                    before: None,
                    limit: FOLLOWED_PAGE_MAX,
                };
                (query, channels)
            })
            .collect()
    }

    /// Request `id` looks for `channels`.
    pub fn asked(&mut self, id: CommandId, channels: BTreeSet<ChannelId>) {
        self.asking.insert(id, channels);
    }

    /// The answer to command `id`, if it was a lookup: true if it found one
    /// looked for (kept, [`Self::get`]). Those looked for and not listed
    /// aren't asked for again; a failure lets them be asked for when they
    /// next show up.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some(looked_for) = self.asking.remove(&id) else {
            return false;
        };
        let Ok(Reply::Conversation(ConversationReply::FollowedThreads(page))) = result else {
            return false;
        };
        let mut found = false;
        for channel in looked_for {
            match page.threads.iter().find(|r| r.thread.id == channel) {
                Some(row) => {
                    self.found.insert(channel, row.thread.clone());
                    found = true;
                }
                None => {
                    self.unknown.insert(channel);
                }
            }
        }
        found
    }

    /// A new signed-in connection: those not found may be asked for again.
    pub fn forget_unknown(&mut self) {
        self.unknown.clear();
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, ErrorCode, FollowedThread, FollowedThreads};

    use super::*;
    use crate::test_id as id;

    fn thread(name: &str) -> Thread {
        Thread {
            id: id(name),
            channel: id("general"),
            root: Some(id(&format!("{name}-root"))),
            workspace: Some(id("acme")),
            created_by: None,
            created_at_ms: 1,
            following: true,
        }
    }

    fn page(threads: &[&str]) -> Result<Reply, BackendError> {
        let threads = threads
            .iter()
            .map(|name| FollowedThread {
                thread: thread(name),
                reply_count: 1,
                last_reply_at_ms: 1,
                recent_authors: Vec::new(),
                last_message_seq: 1,
                last_read_seq: 0,
                unread: true,
                activity_ms: 1,
                root: None,
            })
            .collect();
        Ok(Reply::Conversation(ConversationReply::FollowedThreads(
            FollowedThreads {
                threads,
                more: false,
                unread_count: 0,
            },
        )))
    }

    #[test]
    fn a_thread_is_looked_for_once_per_workspace_and_not_again_when_not_found() {
        let mut l = ThreadLookups::default();
        let acme = Some(id("acme"));
        l.want(acme, id("t1"));
        l.want(acme, id("t2"));
        l.want(acme, id("t1"));
        let asks = l.take();
        assert_eq!(asks.len(), 1, "one request for the workspace");
        let (query, channels) = asks.into_iter().next().unwrap();
        assert_eq!(query.workspace, acme);
        assert_eq!(query.before, None, "the first page");
        assert_eq!(channels.len(), 2);
        l.asked(7, channels);
        l.want(acme, id("t1"));
        assert!(l.take().is_empty(), "on its way: not asked again");

        assert!(l.replied(7, &page(&["t1"])));
        assert_eq!(l.get(id("t1")), Some(&thread("t1")));
        assert_eq!(l.get(id("t2")), None);
        l.want(acme, id("t2"));
        assert!(l.take().is_empty(), "not listed: not asked again");
        assert!(!l.replied(8, &page(&["t2"])), "not a lookup");
        assert_eq!(l.get(id("t2")), None);

        l.forget_unknown();
        l.want(acme, id("t2"));
        assert_eq!(l.take().len(), 1, "a new connection asks again");
    }

    #[test]
    fn a_failed_lookup_is_asked_for_again() {
        let mut l = ThreadLookups::default();
        l.want(None, id("t1"));
        let (_, channels) = l.take().pop().unwrap();
        l.asked(1, channels);
        let failed: Result<Reply, BackendError> =
            Err(ApiError::new(ErrorCode::Unavailable, "down").into());
        assert!(!l.replied(1, &failed));
        l.want(None, id("t1"));
        assert_eq!(l.take().len(), 1);
    }

    /// G107: a thread found by a lookup says whether you follow it as the
    /// toggle answers, both ways.
    #[test]
    fn a_found_thread_follows_the_toggle() {
        let mut l = ThreadLookups::default();
        l.want(None, id("t1"));
        let (_, channels) = l.take().pop().unwrap();
        l.asked(1, channels);
        l.replied(1, &page(&["t1"]));
        let set = |following| ThreadFollowing {
            thread: id("t1"),
            following,
        };
        assert!(l.followed(set(false)));
        assert_eq!(l.get(id("t1")).map(|t| t.following), Some(false));
        assert!(!l.followed(set(false)), "the same again");
        assert!(l.followed(set(true)));
        assert_eq!(l.get(id("t1")).map(|t| t.following), Some(true));
        assert!(
            !l.followed(ThreadFollowing {
                thread: id("t2"),
                following: true,
            }),
            "not found: nothing to say"
        );
    }
}
