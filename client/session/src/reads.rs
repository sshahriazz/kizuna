//! What views read: the engine's state, and what the binding keeps
//! (the announcement).

use std::time::{Duration, Instant};

use kizuna_client_core::backend::{
    ChannelId, CommandId, Network, ServerInfo, SignedOutReason, Status,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::{Engine, UpdateRequired};
use kizuna_client_store::{Access, Notifications, ReadStates};
use kizuna_client_store::{
    AuditLog, ChannelFiles, Channels, DataRequests, DeviceSessions, Dms, Downloads, Drafts,
    FileSaves, Forums, HeldMessages, Invitations, Layout, Messages, People, Pins, Presences, Saved,
    Scheduled, Settings, Threads, TypingLine, Uploads, Workspaces,
};

use crate::{Announcement, ScreenState, Session, screen_state};

impl Session {
    /// The engine, for views that read a topic's state or revision.
    #[must_use]
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The server's address (`https://chat.example.org`, no trailing `/`),
    /// for links people share (an invite link); `None` in the simulation.
    #[must_use]
    pub fn server_url(&self) -> Option<&str> {
        self.host.base_url.as_deref()
    }

    /// Messages per channel (the open one and the recently opened), the
    /// subscriptions, channel heads, and your messages on their way.
    #[must_use]
    pub fn messages(&self) -> &Messages {
        self.engine.messages()
    }

    /// Who people are: the signed-in person and the authors seen so far.
    #[must_use]
    pub fn people(&self) -> &People {
        self.engine.people()
    }

    /// The person's workspaces on a live server, as it last said (empty
    /// and not loaded signed out, or in the simulation).
    #[must_use]
    pub fn workspaces(&self) -> &Workspaces {
        self.engine.workspaces()
    }

    /// Each workspace's channels and categories, as the server last said:
    /// `channels().get(workspace)`, with `loaded`, `fetching` and `error`
    /// per workspace. Empty until [`Session::fetch_channels`] asks.
    #[must_use]
    pub fn channels(&self) -> &Channels {
        self.engine.channels()
    }

    /// Where the person is signed in (after [`Session::fetch_sessions`]).
    #[must_use]
    pub fn sessions(&self) -> &DeviceSessions {
        self.engine.sessions()
    }

    /// The person's preferences (fetched on every signed-in connection not
    /// resumed).
    #[must_use]
    pub fn settings(&self) -> &Settings {
        self.engine.settings()
    }

    /// The person's layout (it comes with the preferences).
    #[must_use]
    pub fn layout(&self) -> &Layout {
        self.engine.layout()
    }

    /// Who is online, of the people watched.
    #[must_use]
    pub fn presences(&self) -> &Presences {
        self.engine.presences()
    }

    /// The invites to the person (once asked for).
    #[must_use]
    pub fn invitations(&self) -> &Invitations {
        self.engine.invitations()
    }

    /// The person's DMs and groups, newest activity first (once asked for).
    #[must_use]
    pub fn dms(&self) -> &Dms {
        self.engine.dms()
    }

    /// The threads inbox (once asked for), and threads by their root.
    #[must_use]
    pub fn threads(&self) -> &Threads {
        self.engine.threads()
    }

    /// Each forum opened: its posts and tags.
    #[must_use]
    pub fn forums(&self) -> &Forums {
        self.engine.forums()
    }

    /// Each pins panel opened.
    #[must_use]
    pub fn pins(&self) -> &Pins {
        self.engine.pins()
    }

    /// The person's saved messages (once asked for).
    #[must_use]
    pub fn saved(&self) -> &Saved {
        self.engine.saved()
    }

    /// The person's scheduled messages (once asked for).
    #[must_use]
    pub fn scheduled(&self) -> &Scheduled {
        self.engine.scheduled()
    }

    /// The person's drafts (once asked for).
    #[must_use]
    pub fn drafts(&self) -> &Drafts {
        self.engine.drafts()
    }

    /// Each held queue opened (a workspace's moderators).
    #[must_use]
    pub fn held_messages(&self) -> &HeldMessages {
        self.engine.held_messages()
    }

    /// Who else is typing in `channel` at `now` (`None`: nobody else).
    #[must_use]
    pub fn typing_line(&self, channel: ChannelId, now: Instant) -> Option<TypingLine> {
        self.engine.typing_line(channel, self.clock.moment(now))
    }

    /// Where each conversation is read up to, its mentions and the "New
    /// messages" divider (once asked for).
    #[must_use]
    pub fn read_states(&self) -> &ReadStates {
        self.engine.read_states()
    }

    /// The inbox and the notification preferences (each once asked for).
    #[must_use]
    pub fn notifications(&self) -> &Notifications {
        self.engine.notifications()
    }

    /// The files being uploaded (C24): attached to a draft, a preview, or
    /// a new picture.
    #[must_use]
    pub fn uploads(&self) -> &Uploads {
        self.engine.uploads()
    }

    /// The download links given for the files shown (C24).
    #[must_use]
    pub fn downloads(&self) -> &Downloads {
        self.engine.downloads()
    }

    /// The files downloaded to this device (C24): on their way, saved or
    /// failed.
    #[must_use]
    pub fn file_saves(&self) -> &FileSaves {
        self.engine.file_saves()
    }

    /// Each channel's files asked for (C24): a page at a time.
    #[must_use]
    pub fn channel_files(&self) -> &ChannelFiles {
        self.engine.channel_files()
    }

    /// Access as loaded (C20): roles, what the person may do, moderation
    /// and screening, per workspace.
    #[must_use]
    pub fn access(&self) -> &Access {
        self.engine.access()
    }

    /// The audit log shown (C25): security activity or a workspace's, a
    /// page at a time.
    #[must_use]
    pub fn audit_log(&self) -> &AuditLog {
        self.engine.audit_log()
    }

    /// The person's data requests and their exports' downloads (C25).
    #[must_use]
    pub fn data_requests(&self) -> &DataRequests {
        self.engine.data_requests()
    }

    /// Who is signed in (live; `None` signed out, or the simulation).
    #[must_use]
    pub fn account(&self) -> Option<&StoredSession> {
        self.engine.account()
    }

    /// Why the server ended the last sign-in, until someone signs in again.
    #[must_use]
    pub fn signed_out(&self) -> Option<SignedOutReason> {
        self.engine.signed_out()
    }

    /// Talking to a real server (else the simulation).
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.engine.is_live()
    }

    /// Who the server said it is when the connection last opened.
    #[must_use]
    pub fn server(&self) -> Option<&ServerInfo> {
        self.engine.server()
    }

    /// The server won't accept this build (the update screen shows).
    #[must_use]
    pub fn update_required(&self) -> Option<&UpdateRequired> {
        self.engine.update_required()
    }

    /// How long until commands may go again, after one was refused for
    /// going too fast (`None`: they may now).
    #[must_use]
    pub fn slow_down(&self, now: Instant) -> Option<Duration> {
        self.engine.slow_down(self.clock.moment(now))
    }

    /// The connection now.
    #[must_use]
    pub fn status(&self) -> Status {
        self.engine.status()
    }

    /// What screens show for the connection now
    /// ([`screen_state()`](fn@crate::screen_state), the function, not its
    /// module): populated, or offline or reconnecting with a banner over
    /// what was saved.
    #[must_use]
    pub fn screen_state(&self) -> ScreenState {
        screen_state(self.engine.status(), self.engine.was_down())
    }

    /// Commands waiting in the outbox for the connection.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.engine.waiting()
    }

    /// Command `id` waits in the outbox for the connection: a dialog that
    /// sent it says it will go when you're back
    /// ([`crate::SessionEvent::Outbox`] says when this may have changed).
    #[must_use]
    pub fn is_waiting(&self, id: CommandId) -> bool {
        self.engine.is_waiting(id)
    }

    /// Commands sent and not yet answered (the outbox's included).
    #[must_use]
    pub fn unanswered(&self) -> usize {
        self.engine.unanswered()
    }

    /// The network Developer → Network last picked.
    #[must_use]
    pub fn network(&self) -> Network {
        self.engine.network()
    }

    /// What screen readers should hear now, if anything: the newest
    /// announcement.
    #[must_use]
    pub fn announcement(&self) -> Option<&Announcement> {
        self.announcements.back()
    }

    /// The announcements kept, oldest first: a live region says each it
    /// hasn't yet (by [`Announcement::serial`]).
    pub fn announcements(&self) -> impl Iterator<Item = &Announcement> {
        self.announcements.iter()
    }
}
