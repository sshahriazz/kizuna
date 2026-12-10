//! What the person may do (slice 10.3): the server's answer, and why not
//! where they can't. The app never works permissions out itself: it reads
//! them here, and fetches them again when the server hints they changed.

use kizuna_contract_access::permissions as wire;

use crate::backend::{ChannelId, WorkspaceId};

/// What a role or a person may be allowed in a workspace: the authz
/// contract's `Capability::ALL` names, in its order (the client doesn't
/// depend on that crate, which brings the server's gRPC; the conformance
/// suite checks these against a real server).
pub const CAPABILITIES: [&str; 14] = [
    "manage_workspace",
    "manage_roles",
    "create_channels",
    "manage_channels",
    "manage_messages",
    "pin_messages",
    "mention_everyone",
    "kick_members",
    "ban_members",
    "timeout_members",
    "manage_invites",
    "view_audit_log",
    "manage_integrations",
    "manage_compliance",
];

/// What can be checked on a channel: the authz contract's
/// `ChannelPermission::ALL` names, in its order.
pub const CHANNEL_PERMISSIONS: [&str; 8] = [
    "view",
    "post",
    "react",
    "pin",
    "manage_messages",
    "mention_everyone",
    "mute",
    "manage",
];

/// Why something isn't allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Because {
    /// Their roles don't allow it there.
    NotGranted,
    /// Timed out in the workspace (everything but seeing and reading).
    TimedOut,
    /// Muted in the channel (posting, reacting, pinning, @everyone).
    Muted,
    /// They haven't agreed to the rules yet (as a mute, everywhere).
    RulesNotAgreed,
}

impl Because {
    /// The contract's.
    #[must_use]
    pub fn to_wire(self) -> wire::Because {
        match self {
            Self::NotGranted => wire::Because::NotGranted,
            Self::TimedOut => wire::Because::TimedOut,
            Self::Muted => wire::Because::Muted,
            Self::RulesNotAgreed => wire::Because::RulesNotAgreed,
        }
    }

    /// The app's (unspecified reads as not granted).
    #[must_use]
    pub fn from_wire(because: wire::Because) -> Self {
        match because {
            wire::Because::TimedOut => Self::TimedOut,
            wire::Because::Muted => Self::Muted,
            wire::Because::RulesNotAgreed => Self::RulesNotAgreed,
            wire::Because::NotGranted | wire::Because::Unspecified => Self::NotGranted,
        }
    }

    /// The tooltip, in the contract's words (the app adds the end of a
    /// timeout or a mute in the reader's own time).
    #[must_use]
    pub fn explain(self) -> &'static str {
        wire::explain(self.to_wire())
    }
}

/// Something not allowed, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denied {
    /// A capability or a channel permission.
    pub name: String,
    pub because: Because,
    /// When a timeout or a mute ends (Unix ms).
    pub until_ms: Option<i64>,
}

/// What the person may do in one channel they can see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelPermissions {
    pub channel: ChannelId,
    /// Of [`CHANNEL_PERMISSIONS`], in its order.
    pub allowed: Vec<String>,
    pub denied: Vec<Denied>,
}

/// What the person may do in a workspace and in each channel of it they
/// can see (`access.fetch_effective_permissions`):
/// the catalog's `EffectivePermissions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectivePermissions {
    pub workspace: WorkspaceId,
    pub owner: bool,
    /// Their most senior role's position (the owner's: above every role).
    pub my_position: i32,
    /// Of [`CAPABILITIES`], in its order.
    pub capabilities: Vec<String>,
    pub denied: Vec<Denied>,
    pub channels: Vec<ChannelPermissions>,
}

/// Whether the person may do something, and why not
/// (the catalog's `allowed_actions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allowed {
    Yes,
    No {
        because: Because,
        /// When a timeout or a mute ends (Unix ms).
        until_ms: Option<i64>,
    },
}

impl Allowed {
    #[must_use]
    pub fn is_yes(self) -> bool {
        self == Self::Yes
    }

    /// The tooltip for a control this disables (`None`: allowed).
    #[must_use]
    pub fn why_not(self) -> Option<&'static str> {
        match self {
            Self::Yes => None,
            Self::No { because, .. } => Some(because.explain()),
        }
    }
}

/// `name` among `allowed` and `denied`: allowed, or why not (not named at
/// all: not granted).
fn decide(allowed: &[String], denied: &[Denied], name: &str) -> Allowed {
    if allowed.iter().any(|a| a == name) {
        return Allowed::Yes;
    }
    denied.iter().find(|d| d.name == name).map_or(
        Allowed::No {
            because: Because::NotGranted,
            until_ms: None,
        },
        |d| Allowed::No {
            because: d.because,
            until_ms: d.until_ms,
        },
    )
}

impl EffectivePermissions {
    /// Whether the person may `capability` in the workspace (one of
    /// [`CAPABILITIES`]: invite, manage channels, roles…).
    #[must_use]
    pub fn may(&self, capability: &str) -> Allowed {
        decide(&self.capabilities, &self.denied, capability)
    }

    /// Whether the person may `permission` in `channel` (one of
    /// [`CHANNEL_PERMISSIONS`]: post, react, pin…). A channel they can't
    /// see allows nothing.
    #[must_use]
    pub fn may_in(&self, channel: ChannelId, permission: &str) -> Allowed {
        match self.channels.iter().find(|c| c.channel == channel) {
            Some(c) => decide(&c.allowed, &c.denied, permission),
            None => Allowed::No {
                because: Because::NotGranted,
                until_ms: None,
            },
        }
    }
}
