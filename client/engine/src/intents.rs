//! The intents the skeleton handles, and the steps they share with the
//! backend's events (fetching, subscribing, forgetting what was signed
//! in). Each marks exactly the topics whose state it changed.

use kizuna_client_core::backend::{ChannelId, CommandId, Moment, PersonId, Profile, WorkspaceId};
use kizuna_client_store::Workspaces;

use crate::{Effect, Engine, Outcome, Topic, requests};

impl Engine {
    /// [`crate::Intent::OpenChannel`].
    pub(crate) fn open_channel(&mut self, channel: ChannelId, now: Moment) -> Outcome {
        // The recently opened, open first. `wanted` is all of them: the
        // store keeps `RECENT + 1` (21), within `SUBSCRIBE_MAX` (24).
        let before = self.messages.wanted();
        let had_window = self.messages.window(channel).is_some();
        let set_changed = self.messages.opened(channel);
        let after = self.messages.wanted();
        if before == after {
            return Outcome::Unchanged;
        }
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

    /// [`crate::Intent::SignOut`]: forgets the session and this device's
    /// state for the person, goes on signed out, and ends it at the server.
    pub(crate) fn sign_out(&mut self) -> Outcome {
        if !self.live {
            return Outcome::Unchanged;
        }
        // Wiped even when nobody is signed in: whatever was left goes.
        self.effects.push(Effect::ForgetAccountState);
        let Some(account) = self.account.take() else {
            return Outcome::Done;
        };
        self.topics.mark(Topic::Account);
        self.effects.push(Effect::ForgetSession);
        self.effects.push(Effect::EndSession { account });
        self.backend.set_session(None);
        self.sync_me();
        self.forget_workspaces();
        Outcome::Done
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

    /// Forgets the workspaces, channels, messages and people (someone
    /// else, or nobody, is signed in).
    pub(crate) fn forget_workspaces(&mut self) {
        if self.workspaces != Workspaces::default() {
            self.workspaces.clear();
            self.topics.mark(Topic::Workspaces);
        }
        for workspace in self.channels.clear() {
            self.topics.mark(Topic::Channels(workspace));
        }
        let heads: Vec<ChannelId> = self.messages.head_channels().collect();
        let subscriptions = !self.messages.wanted().is_empty()
            || !self.messages.subscribed().is_empty()
            || !self.messages.refused().is_empty();
        for channel in self.messages.clear() {
            self.topics.mark(Topic::Messages(channel));
        }
        for channel in heads {
            self.topics.mark(Topic::Head(channel));
        }
        if subscriptions {
            self.topics.mark(Topic::Subscriptions);
        }
        // Compared whole: only on signing out or in.
        let before = self.people.clone();
        self.people.clear();
        if self.people != before {
            self.topics.mark(Topic::People);
        }
    }

    /// The people store's idea of who is signed in follows the account.
    /// The account's id enters here, from the sign-in (the identity API's
    /// text): one that isn't a UUID leaves nobody known (and is logged),
    /// never an empty id.
    pub(crate) fn sync_me(&mut self) {
        let me = match &self.account {
            None => None,
            Some(a) => match PersonId::parse(&a.principal.id) {
                Ok(id) => Some(Profile {
                    id,
                    username: a.principal.username.clone(),
                    display_name: a.principal.display_name.clone(),
                }),
                Err(e) => {
                    self.effects
                        .push(Effect::Warn(format!("the signed-in person's id: {e}")));
                    None
                }
            },
        };
        if self.people.set_me(me) {
            self.topics.mark(Topic::People);
        }
    }
}
