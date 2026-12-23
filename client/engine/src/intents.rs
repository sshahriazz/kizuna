//! Workspaces, channels and subscriptions: the intents, and the steps
//! they share with the backend's events (fetching, subscribing). Each
//! marks exactly the topics whose state it changed.

use kizuna_client_core::backend::{ChannelId, CommandId, Moment, WorkspaceId};

use crate::{Engine, Outcome, Topic, requests};

impl Engine {
    /// [`crate::Intent::OpenChannel`].
    pub(crate) fn open_channel(&mut self, channel: ChannelId, now: Moment) -> Outcome {
        self.open_window(channel, false, now)
    }

    /// [`crate::ConversationIntent::OpenThread`]: the thread's window
    /// beside the open channel, which stays open (9.3).
    /// A forum post's title and tags are kept while it is one of the last
    /// opened, whatever its forum shows.
    pub(crate) fn open_thread(&mut self, thread: ChannelId, now: Moment) -> Outcome {
        self.forums.opened(thread);
        self.open_window(thread, true, now)
    }

    /// Opens `channel`'s window, as the open channel or `beside` it.
    fn open_window(&mut self, channel: ChannelId, beside: bool, now: Moment) -> Outcome {
        // The recently opened, open first. `wanted` is all of them: the
        // store keeps `RECENT + 1` (21), within `SUBSCRIBE_MAX` (24).
        let before = self.messages.wanted();
        let had_window = self.messages.window(channel).is_some();
        let set_changed = if beside {
            self.messages.opened_beside(channel)
        } else {
            self.messages.opened(channel)
        };
        let after = self.messages.wanted();
        if before == after {
            return Outcome::Unchanged;
        }
        self.tags_heard();
        // Which is open, or which are recent.
        self.topics.mark(Topic::Subscriptions);
        if !had_window {
            // A new, empty window (its first page follows).
            self.topics.mark(Topic::Messages(channel));
        }
        for dropped in before.iter().filter(|c| !after.contains(c)) {
            // No longer recent: its window is forgotten.
            self.topics.mark(Topic::Messages(*dropped));
        }
        if set_changed && self.status.is_connected() {
            self.subscribe(now);
        }
        Outcome::Done
    }

    /// [`crate::Intent::FetchChannels`].
    pub(crate) fn fetch_channels(&mut self, workspace: WorkspaceId, now: Moment) -> Outcome {
        Outcome::Sent(self.ask_channels(workspace, now))
    }

    /// [`crate::Intent::RefreshWorkspaces`].
    pub(crate) fn refresh_workspaces(&mut self, now: Moment) -> Outcome {
        if self.workspaces.fetching() {
            return Outcome::Unchanged;
        }
        self.fetch_workspaces(now)
            .map_or(Outcome::Unchanged, Outcome::Sent)
    }

    /// Sends `conversation.fetch_channels` for `workspace` (an older fetch
    /// is superseded); its id.
    pub(crate) fn ask_channels(&mut self, workspace: WorkspaceId, now: Moment) -> CommandId {
        let was_fetching = self.channels.fetching(workspace);
        let id = self.send(requests::channels(workspace), now);
        self.channels.asked(workspace, id);
        if !was_fetching {
            self.topics.mark(Topic::Channels(workspace));
        }
        id
    }

    /// Sends `directory.fetch_my_workspaces` when there is someone to ask
    /// for (live and signed in); its id. A fetch on its way is superseded.
    pub(crate) fn fetch_workspaces(&mut self, now: Moment) -> Option<CommandId> {
        if !self.signed_in_live() {
            return None;
        }
        let was_fetching = self.workspaces.fetching();
        let id = self.send(requests::my_workspaces(), now);
        self.workspaces.asked(id);
        if !was_fetching {
            self.topics.mark(Topic::Workspaces);
        }
        Some(id)
    }

    /// Channels the person can no longer see (refused, archived, their
    /// workspace gone): their windows and places among the recent go, and
    /// with them what this device kept of them (O5); subscribed again
    /// without them.
    pub(crate) fn forget_channels(&mut self, gone: &[ChannelId], now: Moment) {
        if gone.is_empty() {
            return;
        }
        let before = self.messages.wanted();
        if !self.messages.forget_channels(gone) {
            return;
        }
        self.topics.mark(Topic::Subscriptions);
        if before != self.messages.wanted() && self.status.is_connected() {
            self.subscribe(now);
        }
    }

    /// Sends `messaging.subscribe_channels` for the channels wanted, when
    /// there is someone to subscribe (live and signed in). What is on its
    /// way shows nowhere: the answer marks [`Topic::Subscriptions`].
    pub(crate) fn subscribe(&mut self, now: Moment) {
        let channels = self.messages.wanted();
        if !self.signed_in_live() || channels.is_empty() {
            return;
        }
        let id = self.send(requests::subscribe(channels), now);
        self.messages.asked_subscribe(id);
    }
}
