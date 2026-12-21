//! The connection: its [`Status`], the app's [`Lifecycle`], the [`Event`]s
//! a poll returns, what the server pushes and says about itself, and the
//! person's sessions.

use std::time::Duration;

use super::{
    AccessPush, BackendError, Category, Channel, ChannelGone, ChannelHead, ChannelId,
    ChannelUpdate, ChatMessage, CommandId, DeviceSessionId, Dm, DraftPushed, ForumPost,
    ForumPostUpdated, ForumTags, HeldMessage, LayoutState, LinkCards, MemberLeft, MessageGone,
    Moment, PersonId, PersonalInvite, PinChange, Platform, Preferences, Presence, Profile,
    ReactionChange, Reply, SavedUpdate, ScheduledMessage, ThreadFollowing, ThreadStart,
    ThreadSummary, Typing, Workspace, WorkspaceId,
};
/// One place the person is signed in (the catalog's `Session`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSession {
    pub id: DeviceSessionId,
    /// "Polash's MacBook".
    pub device_name: String,
    pub platform: Platform,
    pub app_version: String,
    /// "Lagos, Nigeria"; empty until places arrive (slice 3.7).
    pub place: String,
    /// Unix milliseconds.
    pub last_seen_at_ms: i64,
    /// The session this app is signed in with.
    pub is_current: bool,
}

/// Something the server pushed (an `Event` frame).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Push {
    /// The person signed in somewhere else.
    SessionOpened(DeviceSession),
    /// One of the person's other sessions ended.
    SessionRevoked { id: DeviceSessionId },
    /// The person changed their preferences on another device: all of
    /// them, now (`identity.preferences_updated`).
    PreferencesUpdated(Preferences),
    /// The person changed their layout on another device: all of it,
    /// now (`identity.layout_updated`).
    LayoutUpdated(LayoutState),
    /// Someone's profile changed (yours on another device, or someone
    /// watched: `identity.profile_updated`).
    ProfileUpdated(Profile),
    /// The presence of someone watched changed (yours as you see it:
    /// `identity.presence_changed`).
    PresenceChanged(Presence),
    /// The person made a workspace on another device.
    WorkspaceCreated(Workspace),
    /// The person joined a workspace on another device.
    WorkspaceJoined(Workspace),
    /// One of the person's workspaces changed (renamed, a new colour, a
    /// new owner…; `directory.workspace_updated`). It says nothing of the
    /// person's own membership (its `joined_at_ms` is 0).
    WorkspaceUpdated(Workspace),
    /// The person reordered their rail on another device: all their
    /// workspaces in rail order (`directory.workspaces_reordered`).
    WorkspacesReordered(Vec<WorkspaceId>),
    /// The person left, was kicked or banned (`directory.member_left`, to
    /// every session of theirs).
    MemberLeft(MemberLeft),
    /// Someone invited the person (`directory.invite_received`, slice
    /// 4.7): it shows in their Inbox.
    InviteReceived(PersonalInvite),
    /// Someone (not this connection) made a channel the person can see
    /// (slice 5.1). Its `can_post` is the base role's answer.
    ChannelCreated(Channel),
    /// Someone (not this connection) made a category.
    CategoryCreated(Category),
    /// A channel's name, topic, slow mode or place changed, with every
    /// channel a move shifted (`conversation.channel_updated`, slice 5.3).
    ChannelUpdated(ChannelUpdate),
    /// A channel was archived: it leaves every list
    /// (`conversation.channel_archived`).
    ChannelArchived(ChannelGone),
    /// The person joined a channel on another device
    /// (`conversation.channel_member_added`, slice 5.2).
    ChannelJoined(Channel),
    /// The person left a channel on another device
    /// (`conversation.channel_member_removed`).
    ChannelLeft(Channel),
    /// The person hid a channel, or showed it again, on another device
    /// (`conversation.channel_hidden`).
    ChannelHidden(Channel),
    /// A group DM changed (people added or gone, a new name), as the
    /// person sees it; someone added learns of it so
    /// (`conversation.dm_updated`, slice 9.2).
    DmUpdated(Dm),
    /// The person left a group DM on another device
    /// (`conversation.dm_left`).
    DmLeft { channel: ChannelId },
    /// The person followed a thread, or stopped, on another device
    /// (`conversation.channel_member_updated`, slice 9.3).
    ThreadFollowing(ThreadFollowing),
    /// A post was made in a forum this connection subscribes to
    /// (`conversation.thread_created`, slice 9.5).
    ForumPostCreated(Box<ForumPost>),
    /// A post's title, tags or pin changed
    /// (`conversation.forum_post_updated`).
    ForumPostUpdated(ForumPostUpdated),
    /// A forum's tags, whole (`conversation.forum_tags_updated`).
    ForumTagsUpdated(ForumTags),
    /// A message in a channel this connection subscribes to (slice 6.1);
    /// the sender's other sessions hear their own messages here too. A
    /// reply comes with its original (7.2), when it can be read. Boxed, as
    /// every big push: the rest stay small.
    MessagePosted(Box<ChatMessage>, Option<Box<ChatMessage>>),
    /// A channel the person can see moved on (no body; its pin count,
    /// 7.5).
    ChannelHeadAdvanced(ChannelHead),
    /// A message's words changed (`messaging.message_edited`, slice 7.1):
    /// the message now.
    MessageEdited(Box<ChatMessage>),
    /// A message was deleted (`messaging.message_deleted`).
    MessageDeleted(MessageGone),
    /// Someone reacted (`messaging.reaction_added`, slice 7.3).
    ReactionAdded(ReactionChange),
    /// Someone took their reaction back (`messaging.reaction_removed`).
    ReactionRemoved(ReactionChange),
    /// A message was pinned (`messaging.message_pinned`, slice 7.5).
    MessagePinned(PinChange),
    /// A message was unpinned (`messaging.message_unpinned`).
    MessageUnpinned(PinChange),
    /// The person saved, unsaved or finished a message on another device,
    /// or a reminder came due (`messaging.saved_updated`).
    SavedUpdated(SavedUpdate),
    /// One of the person's scheduled messages changed: on another device,
    /// or sent, or failed (`messaging.scheduled_updated`).
    ScheduledUpdated(ScheduledMessage),
    /// A held message was decided: the author's, or one the person
    /// reviewed on another device (`messaging.held_message_updated`, slice
    /// 10.4).
    HeldMessageUpdated(Box<HeldMessage>),
    /// A thread was made under a message (`messaging.thread_started`,
    /// slice 9.3).
    ThreadStarted(ThreadStart),
    /// A thread has a new reply (`messaging.thread_updated`): its summary
    /// now.
    ThreadUpdated(ThreadSummary),
    /// Someone is typing (`messaging.typing_started`, slice 8.2).
    TypingStarted(Typing),
    /// The person's draft changed on another device
    /// (`messaging.draft_updated`, slice 6.4).
    DraftUpdated(DraftPushed),
    /// A message's link cards came (`messaging.link_cards_updated`, slice
    /// 11.3).
    LinkCardsUpdated(LinkCards),
    /// Read state, the inbox, alerts and notification preferences
    /// (`readstate.*`, C23).
    ReadState(super::readstate::ReadStatePush),
    /// Roles, channel access, moderation, screening, and the hint that
    /// permissions changed (C20, [`AccessPush`]).
    Access(AccessPush),
    /// The audit log and data-subject requests (`audit.event_recorded`,
    /// `compliance.data_request_updated`, C25).
    Compliance(super::compliance::CompliancePush),
}

/// What the server said about itself when the connection opened
/// (`Welcome`; the catalog's `ServerInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    pub server_version: String,
    pub protocol: u32,
    pub min_client_version: String,
    pub heartbeat_interval: Duration,
    /// This connection's session (hex).
    pub session_id: String,
    /// The person signed in on it; `None` while signed out.
    pub principal_id: Option<PersonId>,
    /// How the session began: new, resumed, or new because resuming
    /// failed (slice 2.4).
    pub start: SessionStart,
    /// The server still holds the person's presence (`Welcome.presence_kept`):
    /// what they last chose on any device stands. `false`: it holds none,
    /// and the app sends its choice again (G65).
    pub presence_kept: bool,
}

/// How a connection's session began (`Welcome.resumed` / `Welcome.resync`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStart {
    /// A new session, nothing asked to resume (the first connection, a
    /// new sign-in, or signed out).
    New,
    /// The detached session came back: the events missed while away are
    /// replayed right after the welcome and subscriptions stand, so
    /// nothing needs fetching again.
    Resumed,
    /// Resuming was asked but couldn't be (the token was too old, unknown
    /// or not this person's, or the events missed were no longer kept): a
    /// new session, and what the app holds must be asked again.
    Resync,
}

/// Why the server ended the sign-in (`Control.SignedOut`, slice 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedOutReason {
    /// Unused for 90 days, or a year old.
    Expired,
    /// Signed out on this device or another, or by an admin.
    Revoked,
    /// The server doesn't know the session.
    Unknown,
    /// The account is turned off.
    AccountDisabled,
}

/// The connection to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Opening it (at start, or coming back online).
    Connecting,
    /// Up; `rtt` is the last round trip.
    Connected { rtt: Duration },
    /// Lost; trying again (`attempt` from 1) at `retry_at`.
    Reconnecting { attempt: u32, retry_at: Moment },
    /// No network: commands wait in the outbox.
    Offline,
    /// It can't connect, and stopped trying by itself: the connection
    /// failed again and again (its thread panicked over and over, O6).
    /// Commands wait in the outbox; only Retry
    /// ([`Backend::retry_now`](super::Backend::retry_now)) tries again
    /// ("Can't connect" with Retry, owner D13).
    Failed,
    /// The app sleeps ([`Lifecycle::Suspend`]): no connection and no
    /// attempts; commands wait in the outbox until it wakes. Also after
    /// [`Event::UpdateRequired`]: stopped until Retry (the update screen
    /// comes from that event, not from this status).
    Suspended,
}

/// The app's life on its device (plan step C5.2), as the host hears it
/// from the OS and hands it on ([`Backend::lifecycle`](super::Backend::lifecycle)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lifecycle {
    /// The computer is about to sleep (or the app goes to the background):
    /// the connection is let go of cleanly and nothing tries to reconnect
    /// until [`Lifecycle::Resume`]; commands wait in the outbox.
    Suspend,
    /// Awake again: connect at once, the backoff starting over; the
    /// session resumes (what was missed is replayed) or, if the server let
    /// it go, catches up as a new connection does. A connection still open
    /// (no `Suspend` came first) is checked, as on a network change.
    Resume,
    /// The network changed (another Wi-Fi, a cable, a VPN, gone or back):
    /// an open connection is checked with a ping and replaced at once if it
    /// doesn't answer in time; one waiting to reconnect tries at once.
    NetworkChanged,
}

impl Status {
    /// Commands go out now (not into the outbox).
    #[must_use]
    pub fn is_connected(self) -> bool {
        matches!(self, Self::Connected { .. })
    }
}

/// What happened since the last [`Backend::poll`](super::Backend::poll).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The connection changed.
    Status(Status),
    /// Command accepted while not connected: it waits in the outbox and goes
    /// out when the connection is back.
    Queued(CommandId),
    /// The server answered command `CommandId`.
    Reply(CommandId, Result<Reply, BackendError>),
    /// A connection opened: who the server is.
    Welcome(ServerInfo),
    /// The server won't accept this build: it stops connecting.
    UpdateRequired {
        min_client_version: String,
        release_url: String,
    },
    /// The session no longer works: the connection goes on signed out
    /// (ping only) and the app asks the person to sign in again.
    SignedOut(SignedOutReason),
    /// The server pushed something.
    Pushed(Push),
    /// Pushes were left out: the app fell behind its connection (a live
    /// backend holds a bounded number between polls), or the server's
    /// queue for this session overflowed (`Control.Resync`). What the app
    /// holds may be stale, so it asks the server again for all of it, as
    /// on a new connection (C11). Answers are never left out; it comes
    /// last in its poll, once however many pushes were.
    Resync,
    /// The heartbeat's heads: the newest seq published in each subscribed
    /// channel the server knows of. Events can arrive out of order, so a
    /// head ahead of what was heard is a gap that may still fill; only a
    /// gap still open a while later is lost (docs/02 §9.2).
    Heads(Vec<(ChannelId, u64)>),
    /// A resumed session's replay has all arrived (O1): every event the
    /// server replayed after its welcome came before this, and what
    /// follows is live. Only after a resumed welcome, once; at once when
    /// nothing was missed. A connection that ends first never says it.
    Replayed,
}
