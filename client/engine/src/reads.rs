//! What views read, each named with the [`crate::Topic`] that says it
//! changed.

use std::time::Duration;

use kizuna_client_core::backend::{
    ChannelId, CommandId, Moment, Network, ServerInfo, SignedOutReason, Status, Thread,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_store::{
    Channels, DeviceSessions, Dms, Drafts, Forums, HeldMessages, Invitations, Layout, Messages,
    People, Pins, Presences, RecentSearches, Saved, Scheduled, Settings, Threads, TypingLine,
    TypingNow, Workspaces,
};

use crate::{Engine, UpdateRequired};

impl Engine {
    /// The connection now ([`crate::Topic::Connection`]).
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// The connection dropped (or the network went) since it was last up:
    /// screens show a banner over what was saved ([`crate::Topic::Connection`]).
    #[must_use]
    pub fn was_down(&self) -> bool {
        self.was_down
    }

    /// Who the server said it is when the connection last opened
    /// ([`crate::Topic::Connection`]).
    #[must_use]
    pub fn server(&self) -> Option<&ServerInfo> {
        self.server.as_ref()
    }

    /// The server won't accept this build ([`crate::Topic::Connection`]).
    #[must_use]
    pub fn update_required(&self) -> Option<&UpdateRequired> {
        self.update_required.as_ref()
    }

    /// The network Developer → Network last picked ([`crate::Topic::Connection`]).
    #[must_use]
    pub fn network(&self) -> Network {
        self.network
    }

    /// How long until your sends may go again after one was refused for
    /// going too fast (`None`: they may now; [`crate::Topic::SlowDown`]).
    /// Other commands the server limits apart: theirs waits quietly.
    #[must_use]
    pub fn slow_down(&self, now: Moment) -> Option<Duration> {
        self.slow_until
            .map(|until| until - now)
            .filter(|left| !left.is_zero())
    }

    /// Commands waiting for the connection, and your sends waiting their
    /// turn (behind "Slow down", or an earlier send to the channel): not
    /// sent yet ([`crate::Topic::Outbox`]).
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.queued.len() + self.retrying.sends_waiting()
    }

    /// Command `id` waits for the connection (sent offline; it goes out on
    /// connecting): a dialog that sent it says it will go when you're back
    /// ([`crate::Topic::Outbox`]).
    #[must_use]
    pub fn is_waiting(&self, id: CommandId) -> bool {
        self.queued.contains(&id)
    }

    /// Commands sent and not yet answered, and your sends waiting their
    /// turn: unsent work, those waiting included ([`crate::Topic::Outbox`]).
    /// What a quit warning counts.
    #[must_use]
    pub fn unanswered(&self) -> usize {
        self.pending.len() + self.retrying.sends_waiting()
    }

    /// Talking to a real server (else the simulation).
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Who is signed in (live; [`crate::Topic::Account`]).
    #[must_use]
    pub fn account(&self) -> Option<&StoredSession> {
        self.account.as_ref()
    }

    /// Why the server ended the last sign-in, until someone signs in
    /// again ([`crate::Topic::Account`]): the app asks to sign in.
    #[must_use]
    pub fn signed_out(&self) -> Option<SignedOutReason> {
        self.signed_out
    }

    /// The person's workspaces ([`crate::Topic::Workspaces`]).
    #[must_use]
    pub fn workspaces(&self) -> &Workspaces {
        &self.workspaces
    }

    /// Each fetched workspace's channels ([`crate::Topic::Channels`]).
    #[must_use]
    pub fn channels(&self) -> &Channels {
        &self.channels
    }

    /// Messages per channel, subscriptions and heads ([`crate::Topic::Messages`],
    /// [`crate::Topic::Subscriptions`], [`crate::Topic::Head`]).
    #[must_use]
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// Who people are ([`crate::Topic::People`]).
    #[must_use]
    pub fn people(&self) -> &People {
        &self.people
    }

    /// Where the person is signed in ([`crate::Topic::Sessions`]).
    #[must_use]
    pub fn sessions(&self) -> &DeviceSessions {
        &self.sessions
    }

    /// The person's preferences ([`crate::Topic::Preferences`]).
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Who is online, and whom the app watches ([`crate::Topic::Presence`]).
    #[must_use]
    pub fn presences(&self) -> &Presences {
        &self.presences
    }

    /// The person's layout ([`crate::Topic::Layout`]).
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The invites to the person ([`crate::Topic::Invitations`]).
    #[must_use]
    pub fn invitations(&self) -> &Invitations {
        &self.invitations
    }

    /// The person's DMs and groups ([`crate::Topic::Dms`]).
    #[must_use]
    pub fn dms(&self) -> &Dms {
        &self.dms
    }

    /// The threads inbox, and threads by their root
    /// ([`crate::Topic::Threads`]).
    #[must_use]
    pub fn threads(&self) -> &Threads {
        &self.threads
    }

    /// The thread whose own channel is `id`, if known: opened, listed, or
    /// looked up for a notification in it (S10).
    #[must_use]
    pub fn thread(&self, id: ChannelId) -> Option<&Thread> {
        self.threads.get(id).or_else(|| self.thread_lookups.get(id))
    }

    /// Each forum opened: its posts and tags ([`crate::Topic::Forum`]).
    #[must_use]
    pub fn forums(&self) -> &Forums {
        &self.forums
    }

    /// Each pins panel opened ([`crate::Topic::Pins`]).
    #[must_use]
    pub fn pins(&self) -> &Pins {
        &self.pins
    }

    /// The person's saved messages ([`crate::Topic::Saved`]).
    #[must_use]
    pub fn saved(&self) -> &Saved {
        &self.saved
    }

    /// The person's scheduled messages ([`crate::Topic::Scheduled`]).
    #[must_use]
    pub fn scheduled(&self) -> &Scheduled {
        &self.scheduled
    }

    /// The person's drafts ([`crate::Topic::Drafts`]).
    #[must_use]
    pub fn drafts(&self) -> &Drafts {
        &self.drafts
    }

    /// What the person searched for lately, newest first, on this device
    /// ([`crate::Topic::RecentSearches`]).
    #[must_use]
    pub fn recent_searches(&self) -> &RecentSearches {
        &self.recent_searches
    }

    /// Each held queue opened ([`crate::Topic::Held`]).
    #[must_use]
    pub fn held_messages(&self) -> &HeldMessages {
        &self.held_messages
    }

    /// Who is typing where ([`crate::Topic::Typing`]).
    #[must_use]
    pub fn typing(&self) -> &TypingNow {
        &self.typing
    }

    /// Who else is typing in `channel` at `now`, as its line shows them
    /// ([`crate::Topic::Typing`]; `None`: nobody else).
    #[must_use]
    pub fn typing_line(&self, channel: ChannelId, now: Moment) -> Option<TypingLine> {
        self.typing.typing_line(channel, self.me_id(), now)
    }
}
