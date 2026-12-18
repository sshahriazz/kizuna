//! The audit log as people read it (C25; slices 3.5 and 10.5): a person's
//! own security activity and a workspace's log of what its admins and
//! moderators did, one entry for both ([`AuditEntry`]), a page at a time,
//! newest first, by the server's cursors ([`AuditQuery`]). The contract
//! owns the closed lists of actions and each word ([`limits`]); the checks
//! the server makes before it reads a workspace's log are mirrored in
//! `query`, in its order.

mod query;

pub use self::query::{AuditCursor, AuditQuery, AuditScope, WorkspaceLogFilter};
use super::{ChannelId, DeviceSessionId, Id, PersonId, RoleId, WorkspaceId};

/// Limits, the closed list of a workspace's actions and the server's
/// words for the audit log, for filters to offer and check, and to show
/// what the server would.
pub mod limits {
    pub use kizuna_contract_audit::{
        ACTIONS_FILTER_MAX, AUDIT_PAGE_DEFAULT, AUDIT_PAGE_MAX, AUDIT_TOTAL_CAP, BAD_RANGE,
        NO_AUDIT_LOG, SECURITY_DAYS, UNKNOWN_ACTION, WORKSPACE_ACTIONS, fields_of,
        is_workspace_action,
    };
}

/// The contract's actions on a person's own account: what security
/// activity names (S17's words for each).
pub mod actions {
    pub use kizuna_contract_audit::{
        ACCOUNT_ERASED, ERASURE_CANCELLED, ERASURE_REFUSED, ERASURE_REQUESTED, EXPORT_DOWNLOADED,
        EXPORT_REQUESTED, PASSKEY_ADDED, PASSKEY_REMOVED, PASSWORD_CHANGED, SESSION_ENDED,
        SIGN_IN_FAILED, SIGNED_IN, SIGNED_IN_NEW_DEVICE, TWO_STEP_ADDED, TWO_STEP_REMOVED,
    };
}

/// An entry's id on the server.
pub type AuditEntryId = Id<AuditEntry>;

/// One entry of the audit log (the catalog's `AuditEntry`): something the
/// person did or that happened to their account (security activity), or
/// something an admin or moderator did in a workspace (its log). The wire
/// leaves out what neither screen shows yet (the catalog's
/// `AuditEntry.actor_kind`, `on_behalf_of`, `grant_id` and `outcome`: the
/// agent activity feed's, 19.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub id: AuditEntryId,
    /// Unix milliseconds.
    pub occurred_at_ms: i64,
    /// The contract's action (`auth.signed_in`, `channel.updated`).
    pub action: String,
    /// What it shows as in security activity; `None` for a workspace's
    /// entry (or a kind newer than this build).
    pub kind: Option<SecurityKind>,
    pub source: AuditSource,
    /// Repeated events grouped ("3 failed sign-ins"); at least 1.
    pub count: u32,
    /// Security activity: the device ("Ada's MacBook"), a short detail
    /// (the method, why a session ended), the session it is about and
    /// where ("Lagos, Nigeria"), each empty when not said.
    pub device: String,
    pub detail: String,
    pub session: Option<DeviceSessionId>,
    pub place: String,
    /// A workspace's log: who did it (`None`: the system).
    pub actor: Option<PersonId>,
    /// To what, and its name when written (people and channels gone since
    /// still read right).
    pub target: Option<AuditTarget>,
    pub target_label: String,
    /// The fields it changed, in the contract's order (`fields_of`).
    pub changes: Vec<AuditChange>,
    /// Why, as the moderator wrote it.
    pub reason: String,
    /// The entry matches its hash chain as the server read it.
    pub chain_verified: bool,
}

impl AuditEntry {
    /// `action` at `occurred_at_ms`, said by Kizuna once, with nothing
    /// more (fill in the rest).
    #[must_use]
    pub fn new(id: AuditEntryId, occurred_at_ms: i64, action: impl Into<String>) -> Self {
        Self {
            id,
            occurred_at_ms,
            action: action.into(),
            kind: None,
            source: AuditSource::Kizuna,
            count: 1,
            device: String::new(),
            detail: String::new(),
            session: None,
            place: String::new(),
            actor: None,
            target: None,
            target_label: String::new(),
            changes: Vec::new(),
            reason: String::new(),
            chain_verified: false,
        }
    }

    /// One of a workspace's admin actions (10.5), not security activity.
    #[must_use]
    pub fn is_workspace_entry(&self) -> bool {
        self.kind.is_none() && limits::is_workspace_action(&self.action)
    }
}

/// What a security event shows as (the contract's `SecurityKind`), and
/// what security activity filters by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SecurityKind {
    /// Signed in on a device seen before.
    SignIn,
    /// A sign-in failed at the identity server.
    FailedSignIn,
    /// The password, a passkey or two-step verification changed.
    MethodChange,
    /// Signed in on a device not seen before.
    NewDevice,
    /// A session ended.
    EndedSession,
    /// An export of their data, or deleting their account (14.1, 14.2).
    DataRequest,
}

impl SecurityKind {
    /// Every kind, in the filter's order.
    pub const ALL: [Self; 6] = [
        Self::SignIn,
        Self::FailedSignIn,
        Self::MethodChange,
        Self::NewDevice,
        Self::EndedSession,
        Self::DataRequest,
    ];
}

/// Who says it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuditSource {
    /// Kizuna itself.
    #[default]
    Kizuna,
    /// The identity server (ZITADEL): sign-ins, failed sign-ins, passkey
    /// and password changes, read from its events.
    Idp,
}

/// What a workspace's entry is about, by the server's `target_kind`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditTarget {
    Person(PersonId),
    Role(RoleId),
    Channel(ChannelId),
    Workspace(WorkspaceId),
    /// A kind this build doesn't know (a newer server's), as sent.
    Other(String),
}

/// The server's words for what an entry is about
/// (`apps/kizuna/src/workspaces/audit_log.rs`).
pub mod target_kinds {
    pub const PERSON: &str = "person";
    pub const ROLE: &str = "role";
    pub const CHANNEL: &str = "channel";
    pub const WORKSPACE: &str = "workspace";
}

impl AuditTarget {
    /// The target `kind` names, with `bytes` its id (checked by the
    /// caller); `None` for no kind.
    #[must_use]
    pub fn of(kind: &str, bytes: [u8; 16]) -> Option<Self> {
        Some(match kind {
            "" => return None,
            target_kinds::PERSON => Self::Person(Id::from_bytes(bytes)),
            target_kinds::ROLE => Self::Role(Id::from_bytes(bytes)),
            target_kinds::CHANNEL => Self::Channel(Id::from_bytes(bytes)),
            target_kinds::WORKSPACE => Self::Workspace(Id::from_bytes(bytes)),
            other => Self::Other(other.to_owned()),
        })
    }

    /// The server's word for its kind.
    #[must_use]
    pub fn kind(&self) -> &str {
        match self {
            Self::Person(_) => target_kinds::PERSON,
            Self::Role(_) => target_kinds::ROLE,
            Self::Channel(_) => target_kinds::CHANNEL,
            Self::Workspace(_) => target_kinds::WORKSPACE,
            Self::Other(kind) => kind,
        }
    }

    /// Its id's 16 bytes (`None` for a kind this build doesn't know).
    #[must_use]
    pub fn bytes(&self) -> Option<[u8; 16]> {
        match self {
            Self::Person(id) => Some(*id.as_bytes()),
            Self::Role(id) => Some(*id.as_bytes()),
            Self::Channel(id) => Some(*id.as_bytes()),
            Self::Workspace(id) => Some(*id.as_bytes()),
            Self::Other(_) => None,
        }
    }
}

/// A field an entry changed, as it was and as it is (the log's words:
/// times in Unix ms, colours `#rrggbb`, yes and no `true`/`false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditChange {
    pub field: String,
    pub before: String,
    pub after: String,
}

/// A page of the audit log, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuditPage {
    pub entries: Vec<AuditEntry>,
    /// Older entries follow the last.
    pub more: bool,
    /// How many match, counted up to [`limits::AUDIT_TOTAL_CAP`].
    pub total: u32,
}

impl AuditPage {
    /// The total is the cap: show "10,000+".
    #[must_use]
    pub fn total_capped(&self) -> bool {
        self.total >= limits::AUDIT_TOTAL_CAP
    }
}

#[cfg(test)]
mod tests;
