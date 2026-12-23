//! Where a notification in a thread happened (S10): a thread the person
//! hasn't opened or listed is looked for ([`kizuna_client_store::ThreadLookups`]),
//! as people's names are asked for, so the inbox and the alerts can name
//! its parent channel and open it there.

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, Moment, Refusal, Reply, WorkspaceId,
};
use kizuna_client_store::ThreadLookup;

use crate::{Engine, Outcome, Topic, requests};

impl Engine {
    /// A notification or alert in `channel` (of `workspace`; `None`: a
    /// DM's): looked for as a thread when it is neither a known thread nor
    /// in its list (the workspace's channels, or the DMs), once that list
    /// is in.
    pub(crate) fn want_thread(&mut self, workspace: Option<WorkspaceId>, channel: ChannelId) {
        // The simulation fetches nothing by itself.
        if !self.signed_in_live() || self.thread(channel).is_some() {
            return;
        }
        let elsewhere = match workspace {
            Some(w) => self
                .channels
                .get(w)
                .is_some_and(|list| list.channel(channel).is_none()),
            None => self.dms.loaded() && self.dms.get(channel).is_none(),
        };
        if elsewhere {
            self.thread_lookups.want(channel);
        }
    }

    /// The inbox's notifications, after it or a list they are in changed.
    pub(crate) fn want_threads(&mut self) {
        let places: Vec<(Option<WorkspaceId>, ChannelId)> = self
            .notifications
            .rows()
            .iter()
            .map(|n| (n.workspace, n.channel))
            .collect();
        for (workspace, channel) in places {
            self.want_thread(workspace, channel);
        }
    }

    /// A server, and nobody signed in to it (the simulation always has
    /// someone).
    fn nobody_signed_in(&self) -> bool {
        self.live && self.account.is_none()
    }

    /// Sends the lookups wanted (dropped with nobody to ask for).
    pub(crate) fn look_up_threads(&mut self, now: Moment) {
        let asks = self.thread_lookups.take();
        if self.nobody_signed_in() {
            return;
        }
        for channels in asks {
            let id = self.send(requests::threads_by_id(channels.clone()), now);
            self.thread_lookups.asked(id, channels);
        }
    }

    /// Command `id`'s answer, if a lookup: the threads it found are known
    /// from now on (the inbox and the alerts name their place).
    pub(crate) fn thread_looked_up(&mut self, id: CommandId, result: &Result<Reply, BackendError>) {
        let Some(found) = self.thread_lookups.replied(id, result) else {
            return;
        };
        // Whoever waits to open something in one hears either way.
        self.topics.mark(Topic::Threads);
        if found {
            self.topics.mark(Topic::Inbox);
        }
    }

    /// [`crate::ConversationIntent::LookUpThread`]: refused with nobody
    /// signed in to a server. Without a connection it waits for one, as
    /// every fetch does.
    pub(crate) fn look_up_thread(&mut self, thread: ChannelId) -> Outcome {
        if self.nobody_signed_in() {
            return Outcome::Refused(Refusal::NotSignedIn);
        }
        self.thread_lookups.look_up(thread);
        self.topics.mark(Topic::Threads);
        Outcome::Done
    }

    /// Where the lookup of the thread whose own channel is `thread` is
    /// (G86). One known otherwise ([`Engine::thread`]) needs none.
    #[must_use]
    pub fn thread_lookup(&self, thread: ChannelId) -> ThreadLookup<'_> {
        self.thread_lookups.state(thread)
    }
}
