//! Threads looked up by their own channel (S10, G86): a notification, an
//! alert or a search result in a thread the person hasn't opened or listed
//! has no place (its parent channel, its root message) until the thread is
//! known.
//!
//! - **Asked together** (`conversation.fetch_threads`), as people are:
//!   wanted, then one request for as many as it takes
//!   ([`FETCH_THREADS_MAX`]), however many rows named them.
//! - **What the answer leaves out** (gone, or not the person's to see) is
//!   [`ThreadLookup::NotFound`] and not asked for again until the next
//!   signed-in connection, or until the person opens something in it
//!   ([`ThreadLookups::look_up`]).
//! - **A request that failed** is [`ThreadLookup::Failed`], with why. Rows
//!   showing up again may ask again, [`TRIES`] times in all (never of a
//!   server without the command); the person opening something always may.
//! - At most [`KEPT`] are kept of each, the newest.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use kizuna_client_core::backend::conversation::limits::FETCH_THREADS_MAX;
use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ConversationReply, Reply, Thread, ThreadFollowing,
};

/// How often rows showing up ask for a thread whose lookup keeps failing,
/// on one connection.
pub const TRIES: u8 = 3;
/// Threads kept as found, and as not found. Well past what the inbox holds
/// at once, so what it shows is never asked for twice.
pub const KEPT: usize = 4_000;

/// Where the lookup of a thread is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadLookup<'a> {
    /// Nobody asked (or it was forgotten).
    NotAsked,
    /// Its answer is on its way.
    Asking,
    Found(&'a Thread),
    /// Gone, or not the person's to see: the server doesn't say which.
    NotFound,
    /// The request failed: why.
    Failed(&'a BackendError),
}

/// Threads by id, the oldest let go of past [`KEPT`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept<T> {
    by_id: BTreeMap<ChannelId, T>,
    order: VecDeque<ChannelId>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            by_id: BTreeMap::new(),
            order: VecDeque::new(),
        }
    }
}

impl<T> Kept<T> {
    fn insert(&mut self, id: ChannelId, value: T) {
        if self.by_id.insert(id, value).is_none() {
            self.order.push_back(id);
        }
        while self.by_id.len() > KEPT {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.by_id.remove(&oldest);
        }
    }

    fn remove(&mut self, id: ChannelId) {
        if self.by_id.remove(&id).is_some() {
            self.order.retain(|k| *k != id);
        }
    }

    fn clear(&mut self) {
        self.by_id.clear();
        self.order.clear();
    }
}

/// The threads looked up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadLookups {
    wanted: BTreeSet<ChannelId>,
    /// Asked for: each request's threads.
    asking: BTreeMap<CommandId, Vec<ChannelId>>,
    /// Left out of an answer.
    unknown: Kept<()>,
    /// Failed: how often, and why the last time.
    failed: Kept<(u8, BackendError)>,
    /// Found, by their own channel.
    found: Kept<Thread>,
}

impl ThreadLookups {
    /// Thread `channel` shows up somewhere: asked for unless on its way,
    /// not found before, or failed too often.
    pub fn want(&mut self, channel: ChannelId) {
        let given_up = self
            .failed
            .by_id
            .get(&channel)
            .is_some_and(|(tries, _)| *tries >= TRIES);
        if given_up || self.unknown.by_id.contains_key(&channel) || self.pending(channel) {
            return;
        }
        self.wanted.insert(channel);
    }

    /// The person is opening something in thread `channel`: asked for
    /// whatever was said before, unless on its way already.
    pub fn look_up(&mut self, channel: ChannelId) {
        self.unknown.remove(channel);
        self.failed.remove(channel);
        self.want(channel);
    }

    /// Thread `f.thread` followed or not (the toggle's answer, or its push
    /// from another device): a found one says so; true if it changed.
    pub fn followed(&mut self, f: ThreadFollowing) -> bool {
        match self.found.by_id.get_mut(&f.thread) {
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
        self.found.by_id.get(&channel)
    }

    /// Where the lookup of thread `channel` is.
    #[must_use]
    pub fn state(&self, channel: ChannelId) -> ThreadLookup<'_> {
        if self.pending(channel) {
            ThreadLookup::Asking
        } else if let Some(t) = self.get(channel) {
            ThreadLookup::Found(t)
        } else if self.unknown.by_id.contains_key(&channel) {
            ThreadLookup::NotFound
        } else if let Some((_, why)) = self.failed.by_id.get(&channel) {
            ThreadLookup::Failed(why)
        } else {
            ThreadLookup::NotAsked
        }
    }

    /// Thread `channel` is wanted, or being asked for.
    #[must_use]
    pub fn pending(&self, channel: ChannelId) -> bool {
        self.wanted.contains(&channel) || self.asking.values().any(|a| a.contains(&channel))
    }

    /// What to ask for now, a request's worth each.
    pub fn take(&mut self) -> Vec<Vec<ChannelId>> {
        let wanted: Vec<ChannelId> = std::mem::take(&mut self.wanted).into_iter().collect();
        wanted
            .chunks(FETCH_THREADS_MAX)
            .map(<[ChannelId]>::to_vec)
            .collect()
    }

    /// Request `id` looks for `channels`.
    pub fn asked(&mut self, id: CommandId, channels: Vec<ChannelId>) {
        self.asking.insert(id, channels);
    }

    /// The answer to command `id`: `None` if it was no lookup, else whether
    /// it found any (kept, [`Self::get`]).
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> Option<bool> {
        let looked_for = self.asking.remove(&id)?;
        let threads = match result {
            Ok(Reply::Conversation(ConversationReply::Threads(threads))) => Ok(threads),
            Ok(_) => Err(BackendError::NotUnderstood),
            Err(e) => Err(e.clone()),
        };
        let mut found = false;
        for channel in looked_for {
            match &threads {
                Ok(threads) => {
                    self.failed.remove(channel);
                    if let Some(t) = threads.iter().find(|t| t.id == channel) {
                        self.found.insert(channel, t.clone());
                        found = true;
                    } else {
                        self.found.remove(channel);
                        self.unknown.insert(channel, ());
                    }
                }
                Err(why) => {
                    let tries = match self.failed.by_id.get(&channel) {
                        // It would say so every time.
                        _ if why.is_unsupported() => TRIES,
                        Some((tries, _)) => *tries,
                        None => 0,
                    };
                    self.failed
                        .insert(channel, (tries.saturating_add(1), why.clone()));
                }
            }
        }
        Some(found)
    }

    /// A new signed-in connection: those not found, or that failed, may be
    /// asked for again.
    pub fn forget_unknown(&mut self) {
        self.unknown.clear();
        self.failed.clear();
    }

    /// Forgets them (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ApiError, ErrorCode};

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

    fn answer(threads: &[&str]) -> Result<Reply, BackendError> {
        Ok(Reply::Conversation(ConversationReply::Threads(
            threads.iter().map(|n| thread(n)).collect(),
        )))
    }

    fn failed(why: &str) -> Result<Reply, BackendError> {
        Err(ApiError::new(ErrorCode::Unavailable, why).into())
    }

    #[test]
    fn threads_are_asked_for_together_and_not_again_when_not_found() {
        let mut l = ThreadLookups::default();
        assert_eq!(l.state(id("t1")), ThreadLookup::NotAsked);
        for name in ["t1", "t2", "t1"] {
            l.want(id(name));
        }
        assert_eq!(l.state(id("t1")), ThreadLookup::Asking);
        let asks = l.take();
        assert_eq!(asks.len(), 1, "one request");
        assert_eq!(asks[0].len(), 2, "each once");
        l.asked(7, asks[0].clone());
        l.want(id("t1"));
        assert!(l.take().is_empty(), "on its way: not asked again");

        assert_eq!(l.replied(7, &answer(&["t1"])), Some(true));
        assert_eq!(l.state(id("t1")), ThreadLookup::Found(&thread("t1")));
        assert_eq!(l.state(id("t2")), ThreadLookup::NotFound);
        l.want(id("t2"));
        assert!(l.take().is_empty(), "not found: not asked again");
        assert_eq!(l.replied(8, &answer(&["t2"])), None, "not a lookup");
        assert_eq!(l.get(id("t2")), None);

        // Opened by the person: asked again at once.
        l.look_up(id("t2"));
        assert_eq!(l.take(), [vec![id("t2")]]);

        l.asked(9, vec![id("t2")]);
        l.replied(9, &answer(&[]));
        l.forget_unknown();
        l.want(id("t2"));
        assert_eq!(l.take().len(), 1, "a new connection asks again");
    }

    #[test]
    fn many_threads_go_in_requests_of_at_most_the_contract_s_max() {
        let mut l = ThreadLookups::default();
        for n in 0..FETCH_THREADS_MAX + 5 {
            l.want(id(&format!("t{n:04}")));
        }
        let sizes: Vec<usize> = l.take().iter().map(Vec::len).collect();
        assert_eq!(sizes, [FETCH_THREADS_MAX, 5]);
    }

    /// A server that is down: a few tries as rows show up, then no more on
    /// this connection; the person opening something may always ask.
    #[test]
    fn a_failing_lookup_is_given_up_on_but_says_why() {
        let mut l = ThreadLookups::default();
        for request in 0..u64::from(TRIES) {
            l.want(id("t1"));
            let asks = l.take();
            assert_eq!(asks.len(), 1, "try {request}");
            l.asked(request, asks[0].clone());
            assert_eq!(l.replied(request, &failed("down")), Some(false));
        }
        l.want(id("t1"));
        assert!(l.take().is_empty(), "no retry loop");
        assert!(matches!(l.state(id("t1")), ThreadLookup::Failed(why) if why.message() == "down"));
        l.look_up(id("t1"));
        assert_eq!(l.state(id("t1")), ThreadLookup::Asking);
        assert_eq!(l.take().len(), 1);
    }

    /// An older server without the command: one request, not one per row.
    #[test]
    fn a_server_that_cant_look_up_is_asked_once() {
        let mut l = ThreadLookups::default();
        l.want(id("t1"));
        l.asked(1, l.clone().take().remove(0));
        l.take();
        l.replied(1, &failed(kizuna_client_core::backend::CANT_DO_YET));
        l.want(id("t1"));
        assert!(l.take().is_empty());
    }

    /// A thread found, then asked for again and left out (the person left
    /// its channel since): not found now.
    #[test]
    fn a_thread_that_went_is_no_longer_found() {
        let mut l = ThreadLookups::default();
        l.asked(1, vec![id("t1")]);
        l.replied(1, &answer(&["t1"]));
        l.look_up(id("t1"));
        l.take();
        l.asked(2, vec![id("t1")]);
        l.replied(2, &answer(&[]));
        assert_eq!(l.state(id("t1")), ThreadLookup::NotFound);
    }

    #[test]
    fn only_so_many_are_kept() {
        let mut l = ThreadLookups::default();
        for n in 0..KEPT + 3 {
            let name = format!("t{n:05}");
            l.asked(1, vec![id(&name)]);
            l.replied(1, &answer(&[&name]));
        }
        assert_eq!(l.found.by_id.len(), KEPT);
        assert_eq!(l.found.order.len(), KEPT);
        assert_eq!(l.get(id("t00000")), None, "the oldest go");
        assert!(l.get(id(&format!("t{:05}", KEPT + 2))).is_some());
    }

    /// G107: a thread found by a lookup says whether you follow it as the
    /// toggle answers, both ways.
    #[test]
    fn a_found_thread_follows_the_toggle() {
        let mut l = ThreadLookups::default();
        l.asked(1, vec![id("t1")]);
        l.replied(1, &answer(&["t1"]));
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
