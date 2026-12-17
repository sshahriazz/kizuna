//! Where a notification in a thread happened (S10): a thread the person
//! hasn't opened or listed is looked for ([`kizuna_client_store::ThreadLookups`]),
//! as people's names are asked for, so the inbox and the alerts can name
//! its parent channel and open it there.

use kizuna_client_core::backend::{BackendError, ChannelId, CommandId, Moment, Reply, WorkspaceId};

use crate::{Engine, Topic, requests};

impl Engine {
    /// A notification or alert in `channel` (of `workspace`; `None`: a
    /// DM's): looked for as a thread when it is neither a known thread nor
    /// in its list (the workspace's channels, or the DMs), once that list
    /// is in.
    pub(crate) fn want_thread(&mut self, workspace: Option<WorkspaceId>, channel: ChannelId) {
        if self.thread(channel).is_some() {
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
            self.thread_lookups.want(workspace, channel);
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

    /// Sends the lookups wanted (dropped with nobody to ask for).
    pub(crate) fn look_up_threads(&mut self, now: Moment) {
        let asks = self.thread_lookups.take();
        if !self.signed_in_live() {
            return;
        }
        for (query, channels) in asks {
            let id = self.send(requests::followed_threads(query), now);
            self.thread_lookups.asked(id, channels);
        }
    }

    /// Command `id`'s answer, if a lookup: the threads it found are known
    /// from now on (the inbox and the alerts name their place).
    pub(crate) fn thread_looked_up(&mut self, id: CommandId, result: &Result<Reply, BackendError>) {
        if self.thread_lookups.replied(id, result) {
            self.topics.mark(Topic::Threads);
            self.topics.mark(Topic::Inbox);
        }
    }
}
