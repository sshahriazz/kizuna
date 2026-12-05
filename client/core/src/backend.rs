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
//! (`kizuna-session`). The live backend ([`crate::live_backend`], slice
//! 2.3) runs the connection on its own Tokio thread behind the same calls,
//! and says when it has news ([`Backend::news`]) instead of a wake time.
//! Until the server has every command, the app runs the
//! [`HybridBackend`]: the live connection, with the mock answering what
//! the server can't yet.

use std::sync::Arc;
use std::time::{Duration, Instant};

pub use kizuna_contract_identity::sessions::Platform;

pub use crate::hybrid_backend::{HybridBackend, Side};
pub use crate::live_backend::LiveBackend;
pub use crate::mock_backend::{MockBackend, Network, Simulation};
/// Wakes whoever drives a backend that has news ([`Backend::news`]).
pub use tokio::sync::Notify;

/// Names a command; its [`Event::Reply`] carries the same id.
pub type CommandId = u64;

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

/// What a workspace is for (the catalog's `Workspace.kind`). Nothing
/// behaves differently by kind yet.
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
}

/// A channel's id and name, as the workspace list carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRef {
    /// A UUID.
    pub id: String,
    /// "general".
    pub name: String,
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
