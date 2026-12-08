//! The seam between the app and the server (software design §6.1, slice
//! 1.11): the app sends [`Command`]s and applies the [`Event`]s that come
//! back. Every screen is built against [`MockBackend`] first; the live
//! backend (WebSocket, resume, backoff) implements the same trait later.
//!
//! The trait is *sans-IO*: the caller says what time it is and asks for
//! what happened ([`Backend::poll`]), and [`Backend::next_wake`] says when
//! to ask again. That keeps backends free of any runtime, makes the mock
//! deterministic (tests drive it with a fake clock), and lets the app run
//! it wherever it likes: the desktop drives it from GPUI timers
//! (`kizuna-session`). The live backend (`kizuna_client_host_native::LiveBackend`,
//! slice 2.3) runs the connection on its own Tokio thread behind the same
//! calls, and says when it has news ([`Backend::news`]) instead of a wake
//! time. Until the server has every command, the app runs the
//! `HybridBackend` (host-native too): the live connection, with the mock
//! answering what the server can't yet.

use std::sync::Arc;
use std::time::{Duration, Instant};

pub use kizuna_contract_identity::sessions::Platform;

pub use crate::mock_backend::{MOCK_EPOCH_MS, MockBackend, Network, RATE_LIMIT_FOR, Simulation};
/// Wakes whoever drives a backend that has news ([`Backend::news`]).
pub use tokio::sync::Notify;

/// Names a command; its [`Event::Reply`] carries the same id.
pub type CommandId = u64;

/// Why a command can't be sent again ([`Backend::resend`] of an id the
/// backend never sent).
pub const NOT_RESENT: &str = "That can't be sent again. Write it again.";

/// What the app asks the server to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Post `text` in `conversation` (a channel, DM or thread key). The
    /// command id is its idempotency key: sent twice, it posts once.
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
        workspace: String,
        expires_in_s: u32,
        max_uses: u32,
    },
    /// `workspace`'s invites that still work (`directory.fetch_invites`).
    FetchInvites { workspace: String },
    /// Stop an invite (`directory.revoke_invite`).
    RevokeInvite { workspace: String, code: String },
    /// Join with an invite (`directory.accept_invite`); a code or a link.
    AcceptInvite { code: String },
    /// `workspace`'s channels the person can see and its categories
    /// (`conversation.fetch_channels`, slice 5.1; a member).
    FetchChannels { workspace: String },
    /// Make a channel in `workspace` (`conversation.create_channel`; needs
    /// `create_channels`). `name` is checked as [`channels::channel_name`]
    /// checks it; `category` is a category's id (`None`: uncategorised);
    /// only [`ChannelKind::is_offered`] kinds and `private: false` are
    /// accepted for now; `topic` may be empty.
    CreateChannel {
        workspace: String,
        name: String,
        kind: ChannelKind,
        category: Option<String>,
        private: bool,
        topic: String,
    },
    /// Make a category in `workspace` (`conversation.create_category`;
    /// needs `manage_channels`, Admins). `name` as [`channels::category_name`].
    CreateCategory { workspace: String, name: String },
    /// Receive these channels' messages live, replacing the set this
    /// connection had (`messaging.subscribe_channels`, slice 6.1; at most
    /// [`messages::SUBSCRIBE_MAX`]).
    SubscribeChannels { channels: Vec<String> },
    /// Post `text` in `channel` (`messaging.send_message`; needs post).
    /// Check it with [`messages::body`] first. The command id is its
    /// idempotency key.
    SendMessage { channel: String, text: String },
    /// These people's profiles (`identity.fetch_profiles`; at most
    /// [`profiles::PROFILES_MAX`] ids). Ids the person may not see are left
    /// out of the answer, like unknown ones.
    FetchProfiles { ids: Vec<String> },
    /// A page of `channel`'s messages from `anchor`
    /// (`messaging.fetch_history`, slice 6.2; needs see). `limit` 0 means
    /// [`messages::HISTORY_PAGE_MAX`], the most a page holds.
    FetchHistory {
        channel: String,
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
    /// That message (a UUID) and the messages either side of it.
    AroundId(String),
}

/// A page of a channel's messages ([`Reply::History`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct History {
    /// Oldest first.
    pub messages: Vec<ChatMessage>,
    /// Older messages exist before the first one here.
    pub more_before: bool,
    /// Newer messages exist after the last one here.
    pub more_after: bool,
    /// The channel's head when the page was read (0: no messages yet).
    pub last_seq: u64,
}

/// An invite link, as people who manage invites see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    /// Canonical (12 characters); shown with [`invites::display_code`].
    pub code: String,
    pub workspace_id: String,
    pub created_by: String,
    pub created_by_name: String,
    pub uses: u32,
    /// `None`: no limit.
    pub max_uses: Option<u32>,
    /// `None`: never.
    pub expires_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub revoked: bool,
}

impl Invite {
    /// "4 / 25", "4 / ∞".
    #[must_use]
    pub fn uses_label(&self) -> String {
        match self.max_uses {
            Some(max) => format!("{} / {max}", self.uses),
            None => format!("{} / ∞", self.uses),
        }
    }
}

/// Invite codes, links, choices and the preview (the contract's).
pub use kizuna_contract_directory::invites;

/// Where a new invite in a workspace of `kind` starts: (seconds it lasts,
/// most uses), 0 meaning never and no limit (owner decision 2026-12-05).
#[must_use]
pub fn invite_defaults(kind: WorkspaceKind) -> (u32, u32) {
    invites::defaults(match kind {
        WorkspaceKind::Team => kizuna_contract_directory::Kind::Team,
        WorkspaceKind::Community => kizuna_contract_directory::Kind::Community,
    })
}

/// What a workspace is for (the catalog's `Workspace.kind`): a team
/// (Slack-shaped) or a community (Discord-shaped). It picks the template,
/// the settings' starting values and the presentation
/// (docs/design/workspace-kinds.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceKind {
    #[default]
    Team,
    Community,
}

impl WorkspaceKind {
    /// "Team", "Community".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Team => "Team",
            Self::Community => "Community",
        }
    }
}

/// Who may get in to a workspace (a workspace setting): a team is always
/// private, a community starts public. Until slice 4.8 both join by invite
/// only, whatever this says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceVisibility {
    /// Invite only, never listed.
    #[default]
    Private,
    /// Listed on Discover; anyone signed in may join (4.8).
    Public,
}

impl WorkspaceVisibility {
    /// Where a new workspace of `kind` starts.
    #[must_use]
    pub fn default_for(kind: WorkspaceKind) -> Self {
        match kind {
            WorkspaceKind::Team => Self::Private,
            WorkspaceKind::Community => Self::Public,
        }
    }

    /// "Private", "Public".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Private => "Private",
            Self::Public => "Public",
        }
    }
}

/// A workspace the person is in (the catalog's `Workspace`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// A UUID.
    pub id: String,
    pub slug: String,
    pub name: String,
    pub kind: WorkspaceKind,
    /// The owner (a UUID): a person, not a role.
    pub owner_id: String,
    /// Where it opens: #general when it was made.
    pub default_channel: Option<ChannelRef>,
    pub member_count: u32,
    /// Unix milliseconds.
    pub created_at_ms: i64,
    /// When the person joined (Unix milliseconds).
    pub joined_at_ms: i64,
    /// Who may get in (slice 5.1; no effect until 4.8).
    pub visibility: WorkspaceVisibility,
}

/// A channel's id and name, as the workspace list carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRef {
    /// A UUID.
    pub id: String,
    /// "general".
    pub name: String,
}

/// Channel and category names, limits and the server's refusals (the
/// conversation contract's, slice 5.1), for forms to check before sending
/// and to show the same words the server would.
pub mod channels {
    pub use kizuna_contract_conversation::{
        CATEGORY_NAME_MAX, CHANNEL_NAME_MAX, GENERAL, KIND_NOT_YET, NO_CATEGORIES, NO_CHANNELS,
        NO_PRIVATE_YET, NO_SUCH_CATEGORY, NOT_A_MEMBER, TOPIC_MAX, TOPIC_TOO_LONG, category_name,
        category_taken, channel_name, channel_taken,
    };
}

/// Message bodies, limits and the server's refusals (the messaging
/// contract's, slice 6.1), for the composer to check before sending and to
/// show the same words the server would.
pub mod messages {
    pub use kizuna_contract_messaging::{
        BODY_MAX, BODY_TOO_LONG, CANNOT_POST, CANNOT_READ, EMPTY_BODY, HISTORY_PAGE_MAX,
        NO_SUCH_MESSAGE, SUBSCRIBE_MAX, TOO_MANY_CHANNELS, body,
    };
}

/// Profile batches (the identity contract's, slice 6.1).
pub mod profiles {
    pub use kizuna_contract_identity::profiles::{PROFILES_MAX, TOO_MANY_PROFILES};
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageKind {
    /// Written by a person: plain text in 6.1 (trimmed, 1 to
    /// [`messages::BODY_MAX`] characters).
    Text(String),
    /// A system message: the author joined the workspace by invite
    /// ("Ada joined #general.").
    Joined,
    /// Its key was destroyed, so nobody can read it any more (slice 6.2):
    /// shown as a muted "This message can't be shown."
    Unreadable,
}

/// A message in a channel (the catalog's `Message`; 6.1's fields).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    /// A UUID.
    pub channel_id: String,
    /// A UUID (v7): an address, not the order.
    pub id: String,
    /// Its place in the channel: the order (ADR 031).
    pub seq: u64,
    /// Who wrote it; for a system message, whom it is about (a UUID).
    pub author_id: String,
    pub kind: MessageKind,
    /// Unix milliseconds.
    pub created_at_ms: i64,
}

impl ChatMessage {
    /// The text a person wrote (`None`: a system message).
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            MessageKind::Text(t) => Some(t),
            MessageKind::Joined | MessageKind::Unreadable => None,
        }
    }
}

/// Where a channel is (the catalog's `ChannelHead`, without the body):
/// what unread compares against (8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelHead {
    /// A UUID.
    pub workspace_id: String,
    /// A UUID.
    pub channel_id: String,
    /// Every channel event (later: edits, deletes, reactions).
    pub last_seq: u64,
    /// New messages only.
    pub last_message_seq: u64,
    /// `None` before the first message.
    pub last_message_id: Option<String>,
    /// Unix milliseconds.
    pub last_message_at_ms: i64,
}

/// A person as others see them (the catalog's `Profile`; 6.1's fields).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// A UUID.
    pub id: String,
    /// Fixed once chosen; empty until the person picks one.
    pub username: String,
    /// May be empty.
    pub display_name: String,
}

/// What a message's author is called when nothing is known about them.
pub const SOMEONE: &str = "Someone";

impl Profile {
    /// What people see them called: their display name, else @username,
    /// else [`SOMEONE`].
    #[must_use]
    pub fn name(&self) -> String {
        let display = self.display_name.trim();
        if !display.is_empty() {
            display.to_owned()
        } else if self.username.is_empty() {
            SOMEONE.to_owned()
        } else {
            format!("@{}", self.username)
        }
    }
}

/// What a channel is for. Only [`ChannelKind::is_offered`] kinds can be
/// created now (5.1: text); the others show as "Coming soon" (announcement
/// 10.4, forum 9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum ChannelKind {
    #[default]
    Text,
    Announcement,
    Forum,
}

impl ChannelKind {
    /// Every kind, in the order the create dialog lists them.
    pub const ALL: [Self; 3] = [Self::Text, Self::Announcement, Self::Forum];

    /// "Text", "Announcement", "Forum".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Announcement => "Announcement",
            Self::Forum => "Forum",
        }
    }

    /// The server creates channels of this kind now (the contract's
    /// `OFFERED_KINDS`); otherwise "Coming soon".
    #[must_use]
    pub fn is_offered(self) -> bool {
        kizuna_contract_conversation::OFFERED_KINDS.contains(&self.to_wire())
    }

    /// The contract's kind (what the wire carries).
    #[must_use]
    pub fn to_wire(self) -> kizuna_contract_conversation::ChannelKind {
        use kizuna_contract_conversation::ChannelKind as Wire;
        match self {
            Self::Text => Wire::Text,
            Self::Announcement => Wire::Announcement,
            Self::Forum => Wire::Forum,
        }
    }

    /// From the wire; unspecified is text.
    #[must_use]
    pub fn from_wire(kind: kizuna_contract_conversation::ChannelKind) -> Self {
        use kizuna_contract_conversation::ChannelKind as Wire;
        match kind {
            Wire::Announcement => Self::Announcement,
            Wire::Forum => Self::Forum,
            Wire::Text | Wire::Unspecified => Self::Text,
        }
    }
}

/// How a workspace's sidebar lists channels (a workspace setting whose
/// starting value follows its kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelList {
    /// A team's: the channels the person joined. Joining arrives with 5.2;
    /// until then every channel they can see, as [`ChannelList::All`].
    #[default]
    Joined,
    /// A community's: every channel the person can see, in categories.
    All,
}

impl ChannelList {
    /// Where a new workspace of `kind` starts.
    #[must_use]
    pub fn default_for(kind: WorkspaceKind) -> Self {
        match kind {
            WorkspaceKind::Team => Self::Joined,
            WorkspaceKind::Community => Self::All,
        }
    }
}

/// A shared, ordered group of channels in a workspace, made by Admins. It
/// carries no permissions; collapsing one is personal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    /// A UUID.
    pub id: String,
    /// A UUID.
    pub workspace_id: String,
    /// 1 to 50 characters, unique in the workspace (case-insensitive).
    pub name: String,
    /// Ascending; ties by id.
    pub position: i32,
}

/// A channel the person can see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// A UUID.
    pub id: String,
    /// A UUID.
    pub workspace_id: String,
    pub kind: ChannelKind,
    /// Its category's id; `None`: uncategorised (listed before the
    /// categories).
    pub category_id: Option<String>,
    /// Lowercase letters, digits and hyphens ("general"; shown as
    /// "#general").
    pub name: String,
    /// May be empty.
    pub topic: String,
    /// Ascending within its category; ties by id.
    pub position: i32,
    /// How many members can see it (the server counts; never the client).
    pub member_count: u32,
    /// Its access list keeps the base role out (private channels: 5.2).
    pub is_private: bool,
    /// Who made it (a UUID); `None` when the server didn't say.
    pub created_by: Option<String>,
    /// Unix milliseconds.
    pub created_at_ms: i64,
    /// Whether the person may post in it (#rules: Admins; #announcements:
    /// Moderators and Admins). A pushed channel carries the answer for the
    /// base role; a fetch gives the person's own.
    pub can_post: bool,
}

/// A workspace's channels the person can see and its categories, in the
/// order the sidebar lists them: categories by position; channels
/// uncategorised first, then by their category's position, then their own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceChannels {
    /// A UUID.
    pub workspace_id: String,
    /// In order.
    pub categories: Vec<Category>,
    /// In order (see [`WorkspaceChannels::sort`]).
    pub channels: Vec<Channel>,
    /// How the sidebar lists them.
    pub channel_list: ChannelList,
    /// The person may create channels here (otherwise the create dialog
    /// says [`channels::NO_CHANNELS`]).
    pub may_create_channels: bool,
    /// The person may create categories here (otherwise
    /// [`channels::NO_CATEGORIES`]).
    pub may_create_categories: bool,
}

impl WorkspaceChannels {
    /// One channel by id.
    #[must_use]
    pub fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id == id)
    }

    /// One channel by name ("general").
    #[must_use]
    pub fn channel_named(&self, name: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.name == name)
    }

    /// One category by id.
    #[must_use]
    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// The sidebar's groups, in order: the uncategorised channels (`None`;
    /// only when there are any, and with any whose category isn't known
    /// here), then every category with its channels (empty ones too).
    #[must_use]
    pub fn sections(&self) -> Vec<(Option<&Category>, Vec<&Channel>)> {
        let loose: Vec<&Channel> = self.channels.iter().filter(|c| self.rank(c) == 0).collect();
        let mut out = Vec::with_capacity(self.categories.len() + 1);
        if !loose.is_empty() {
            out.push((None, loose));
        }
        for category in &self.categories {
            let inside = self
                .channels
                .iter()
                .filter(|c| c.category_id.as_deref() == Some(category.id.as_str()))
                .collect();
            out.push((Some(category), inside));
        }
        out
    }

    /// Adds `channel`, or updates it if it is here already; keeps the
    /// order. False if nothing changed (or it belongs to another
    /// workspace).
    pub fn add_channel(&mut self, channel: &Channel) -> bool {
        if channel.workspace_id != self.workspace_id {
            return false;
        }
        match self.channels.iter_mut().find(|c| c.id == channel.id) {
            Some(have) if have == channel => return false,
            Some(have) => have.clone_from(channel),
            None => self.channels.push(channel.clone()),
        }
        self.sort();
        true
    }

    /// Adds `category`, or updates it if it is here already; keeps the
    /// order. False if nothing changed (or it belongs to another
    /// workspace).
    pub fn add_category(&mut self, category: &Category) -> bool {
        if category.workspace_id != self.workspace_id {
            return false;
        }
        match self.categories.iter_mut().find(|c| c.id == category.id) {
            Some(have) if have == category => return false,
            Some(have) => have.clone_from(category),
            None => self.categories.push(category.clone()),
        }
        self.sort();
        true
    }

    /// Puts categories and channels in the sidebar's order (see the type).
    pub fn sort(&mut self) {
        self.categories
            .sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
        let mut channels = std::mem::take(&mut self.channels);
        channels.sort_by(|a, b| {
            (self.rank(a), a.position, &a.id).cmp(&(self.rank(b), b.position, &b.id))
        });
        self.channels = channels;
    }

    /// 0 for uncategorised (or an unknown category), else 1 + the
    /// category's place.
    fn rank(&self, channel: &Channel) -> usize {
        channel
            .category_id
            .as_deref()
            .and_then(|id| self.categories.iter().position(|c| c.id == id))
            .map_or(0, |i| i + 1)
    }
}

/// A workspace name as the server keeps it (trimmed, 1 to 64 characters),
/// checked the same way the server does; `Err` is the reason to show.
pub use kizuna_contract_directory::{MAX_NAME_CHARS as MAX_WORKSPACE_NAME, workspace_name};

/// Who may create workspaces on this server (the catalog's `Policy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspacePolicy {
    /// The server lets only its admins create workspaces.
    pub admins_only: bool,
    /// This person may create one now.
    pub may_create: bool,
}

/// Which sessions [`Command::RevokeSessions`] signs out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeTarget {
    /// One, by [`DeviceSession::id`].
    One(String),
    /// Every one but this device's.
    AllOthers,
}

/// One place the person is signed in (the catalog's `Session`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSession {
    /// A UUID.
    pub id: String,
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
    SessionRevoked { id: String },
    /// The person made a workspace on another device.
    WorkspaceCreated(Workspace),
    /// The person joined a workspace on another device.
    WorkspaceJoined(Workspace),
    /// Someone (not this connection) made a channel the person can see
    /// (slice 5.1). Its `can_post` is the base role's answer.
    ChannelCreated(Channel),
    /// Someone (not this connection) made a category.
    CategoryCreated(Category),
    /// A message in a channel this connection subscribes to (slice 6.1);
    /// the sender's other sessions hear their own messages here too.
    MessagePosted(ChatMessage),
    /// A channel the person can see moved on (no body).
    ChannelHeadAdvanced(ChannelHead),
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
        channels: Vec<String>,
        refused: Vec<String>,
    },
    /// The message just posted ([`Command::SendMessage`]): its id, place
    /// and time; the body is what was sent.
    MessageSent {
        id: String,
        seq: u64,
        created_at_ms: i64,
    },
    /// The profiles asked for that the person may see.
    Profiles(Vec<Profile>),
    /// A page of a channel's messages ([`Command::FetchHistory`]).
    History(History),
}

/// Why a command didn't work, in words for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// The server failed or refused it; trying again may work.
    Server(String),
    /// Too many of these too fast (`RATE_LIMITED`): nothing was done; the
    /// same command may go again after `retry_after`.
    RateLimited { retry_after: Duration },
}

impl BackendError {
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Server(m) => m,
            Self::RateLimited { .. } => "Slow down",
        }
    }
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
    /// The person signed in on it (a UUID); `None` while signed out.
    pub principal_id: Option<String>,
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
    Reconnecting { attempt: u32, retry_at: Instant },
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

/// What happened since the last [`Backend::poll`].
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

/// A server connection, real or simulated.
pub trait Backend {
    /// Sends `command` (or queues it while not connected).
    fn send(&mut self, command: Command, now: Instant) -> CommandId;

    /// Sends `command` again as command `id`, one the server answered with
    /// an error (Retry, slice 6.3): the same id, so the same idempotency
    /// key. A server that did the first one after all (only its answer was
    /// lost) answers with that first result instead of doing it twice; one
    /// whose failure undid it does it now. The [`Event::Reply`] carries
    /// `id`. An `id` this backend never sent is answered with an error
    /// ([`NOT_RESENT`]); one still on its way is left to its first answer.
    fn resend(&mut self, id: CommandId, command: Command, now: Instant);

    /// What happened up to `now`, oldest first.
    fn poll(&mut self, now: Instant) -> Vec<Event>;

    /// When [`Backend::poll`] next has something (a reply, a reconnect
    /// attempt); `None` when nothing is pending.
    fn next_wake(&self) -> Option<Instant>;

    /// The connection now.
    fn status(&self) -> Status;

    /// Developer → Network: applies a simulated fault. False if this backend
    /// can't simulate (a live one).
    fn simulate(&mut self, _simulation: Simulation, _now: Instant) -> bool {
        false
    }

    /// Reconnect now instead of waiting for the next attempt (Retry).
    fn retry_now(&mut self, _now: Instant) {}

    /// Connects as this session from now on (`None`: signed out); a live
    /// connection reconnects with it at once. The simulation ignores it.
    fn set_session(&mut self, _token: Option<String>) {}

    /// Notified whenever [`Backend::poll`] has something that no
    /// [`Backend::next_wake`] foretold (a live connection's frames); `None`
    /// for backends that only change when polled.
    fn news(&self) -> Option<Arc<Notify>> {
        None
    }
}
