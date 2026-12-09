//! What the app asks the server ([`Command`]) and what comes back
//! ([`Reply`]; failures are [`super::BackendError`]).

use super::{
    Category, CategoryId, Channel, ChannelId, ChannelKind, DeviceSession, DeviceSessionId, History,
    Invite, MessageId, PersonId, Profile, Workspace, WorkspaceChannels, WorkspaceId, WorkspaceKind,
    WorkspacePolicy,
};
/// What the app asks the server to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Post `text` in `conversation` (a channel, DM or thread key). The
    /// command id is its idempotency key: sent twice, it posts once. The
    /// simulation's only (the mock screens' keys, not server ids): the
    /// server never says yes to it.
    Post { conversation: String, text: String },
    /// Measure the round trip.
    Ping,
    /// Where the person is signed in (`identity.fetch_sessions`, slice 3.3).
    FetchSessions,
    /// Sign out other sessions (`identity.revoke_session`).
    RevokeSessions(RevokeTarget),
    /// The person's workspaces and whether they may create one
    /// (`directory.fetch_my_workspaces`, slice 4.1).
    FetchMyWorkspaces,
    /// Make a workspace the person owns (`directory.create_workspace`).
    CreateWorkspace { name: String, kind: WorkspaceKind },
    /// A new invite link to `workspace` (`directory.create_invite`, slice
    /// 4.2): seconds it lasts (0 never), most uses (0 no limit), each one
    /// of the offered choices.
    CreateInvite {
        workspace: WorkspaceId,
        expires_in_s: u32,
        max_uses: u32,
    },
    /// `workspace`'s invites that still work (`directory.fetch_invites`).
    FetchInvites { workspace: WorkspaceId },
    /// Stop an invite (`directory.revoke_invite`).
    RevokeInvite {
        workspace: WorkspaceId,
        code: String,
    },
    /// Join with an invite (`directory.accept_invite`); a code or a link.
    AcceptInvite { code: String },
    /// `workspace`'s channels the person can see and its categories
    /// (`conversation.fetch_channels`, slice 5.1; a member).
    FetchChannels { workspace: WorkspaceId },
    /// Make a channel in `workspace` (`conversation.create_channel`; needs
    /// `create_channels`). `name` is checked as
    /// [`channels::channel_name`](super::channels::channel_name) checks it;
    /// `category` is a category's id (`None`: uncategorised); only
    /// [`ChannelKind::is_offered`] kinds and `private: false` are accepted
    /// for now; `topic` may be empty.
    CreateChannel {
        workspace: WorkspaceId,
        name: String,
        kind: ChannelKind,
        category: Option<CategoryId>,
        private: bool,
        topic: String,
    },
    /// Make a category in `workspace` (`conversation.create_category`;
    /// needs `manage_channels`, Admins). `name` as
    /// [`channels::category_name`](super::channels::category_name).
    CreateCategory {
        workspace: WorkspaceId,
        name: String,
    },
    /// Receive these channels' messages live, replacing the set this
    /// connection had (`messaging.subscribe_channels`, slice 6.1; at most
    /// [`messages::SUBSCRIBE_MAX`](super::messages::SUBSCRIBE_MAX)).
    SubscribeChannels { channels: Vec<ChannelId> },
    /// Post `text` in `channel` (`messaging.send_message`; needs post).
    /// Check it with [`messages::body`](super::messages::body) first. The
    /// command id is its idempotency key.
    SendMessage { channel: ChannelId, text: String },
    /// These people's profiles (`identity.fetch_profiles`; at most
    /// [`profiles::PROFILES_MAX`](super::profiles::PROFILES_MAX) ids). Ids
    /// the person may not see are left out of the answer, like unknown
    /// ones.
    FetchProfiles { ids: Vec<PersonId> },
    /// A page of `channel`'s messages from `anchor`
    /// (`messaging.fetch_history`, slice 6.2; needs see). `limit` 0 means
    /// [`messages::HISTORY_PAGE_MAX`](super::messages::HISTORY_PAGE_MAX),
    /// the most a page holds.
    FetchHistory {
        channel: ChannelId,
        anchor: HistoryAnchor,
        limit: u32,
    },
}

/// Where a page of history starts ([`Command::FetchHistory`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAnchor {
    /// The newest messages.
    Latest,
    /// Messages with a smaller seq (scrolling up).
    Before(u64),
    /// Messages with a larger seq (scrolling down; catching up).
    After(u64),
    /// That seq and the messages either side of it.
    AroundSeq(u64),
    /// That message and the messages either side of it.
    AroundId(MessageId),
}

/// Which sessions [`Command::RevokeSessions`] signs out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeTarget {
    /// One, by [`DeviceSession::id`].
    One(DeviceSessionId),
    /// Every one but this device's.
    AllOthers,
}

/// The server's answer to a command that worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Posted; `seq` is its place in the conversation.
    Posted {
        seq: u64,
    },
    Pong,
    /// Every active session, this device first.
    Sessions(Vec<DeviceSession>),
    /// How many sessions were signed out (0: they already were).
    SessionsRevoked(u32),
    /// The person's workspaces, oldest membership first, and the policy.
    MyWorkspaces {
        workspaces: Vec<Workspace>,
        policy: WorkspacePolicy,
    },
    /// The workspace just made.
    WorkspaceCreated(Workspace),
    /// The invite just made, or just revoked.
    Invite(Invite),
    /// A workspace's invites that still work, newest first.
    Invites(Vec<Invite>),
    /// The workspace joined (or already in).
    Joined(Workspace),
    /// A workspace's channels and categories ([`Command::FetchChannels`]).
    Channels(WorkspaceChannels),
    /// The channel just made ([`Command::CreateChannel`]).
    ChannelCreated(Channel),
    /// The category just made ([`Command::CreateCategory`]).
    CategoryCreated(Category),
    /// The channels this connection now receives, in the order asked, and
    /// those refused (unknown, or not visible to the person).
    Subscribed {
        channels: Vec<ChannelId>,
        refused: Vec<ChannelId>,
    },
    /// The message just posted ([`Command::SendMessage`]): its id, place
    /// and time; the body is what was sent.
    MessageSent {
        id: MessageId,
        seq: u64,
        created_at_ms: i64,
    },
    /// The profiles asked for that the person may see.
    Profiles(Vec<Profile>),
    /// A page of a channel's messages ([`Command::FetchHistory`]).
    History(History),
}
