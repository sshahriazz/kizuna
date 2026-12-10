//! The connection: its [`Status`], the [`Event`]s a poll returns, what
//! the server pushes and says about itself, and the person's sessions.

use std::time::Duration;

use super::{
    BackendError, Category, Channel, ChannelGone, ChannelHead, ChannelId, ChannelUpdate,
    ChatMessage, CommandId, DeviceSessionId, Dm, ForumPost, ForumPostUpdated, ForumTags,
    LayoutState, MemberLeft, Moment, PersonId, PersonalInvite, Platform, Preferences, Presence,
    Profile, Reply, ThreadFollowing, Workspace, WorkspaceId,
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
    /// the sender's other sessions hear their own messages here too.
    MessagePosted(ChatMessage),
    /// A channel the person can see moved on (no body).
    ChannelHeadAdvanced(ChannelHead),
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
}
