//! Workspaces, their invites and who may create them.

use super::{ChannelId, PersonId, WorkspaceAbout, WorkspaceId};

/// An invite link (the catalog's `Invite`), as people who manage invites
/// see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    /// Canonical (12 characters); shown with [`invites::display_code`].
    pub code: String,
    pub workspace_id: WorkspaceId,
    pub created_by: PersonId,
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

    /// The link people share, `<server>/invite/ABCD-EFGH-JKMN` (the
    /// catalog's `invite_link`): the same text in the invite modal, the
    /// invites page and the revoke confirmation.
    #[must_use]
    pub fn link(&self, server: &str) -> String {
        invites::invite_link(server, &self.code)
    }
}

/// Invite codes, links, choices and the preview (the contract's).
pub use kizuna_contract_directory::invites;
/// Invite links handed to the app from outside (the contract's, G78).
pub use kizuna_contract_directory::links;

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
    pub id: WorkspaceId,
    pub slug: String,
    pub name: String,
    pub kind: WorkspaceKind,
    /// The owner: a person, not a role.
    pub owner_id: PersonId,
    /// Where it opens: #general when it was made.
    pub default_channel: Option<ChannelRef>,
    pub member_count: u32,
    /// Unix milliseconds.
    pub created_at_ms: i64,
    /// When the person joined (Unix milliseconds).
    pub joined_at_ms: i64,
    /// Who may get in (slice 5.1; no effect until 4.8).
    pub visibility: WorkspaceVisibility,
    /// Its description, icon colour, category and language (4.6, 4.8).
    pub about: WorkspaceAbout,
}

/// A channel's id and name, as the workspace list carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRef {
    pub id: ChannelId,
    /// "general".
    pub name: String,
}

/// A workspace name as the server keeps it (trimmed, 1 to 64 characters),
/// checked the same way the server does; `Err` is the reason to show.
pub use kizuna_contract_directory::{MAX_NAME_CHARS as MAX_WORKSPACE_NAME, workspace_name};

/// Who may create workspaces on this server (the catalog's `InstancePolicy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspacePolicy {
    /// The server lets only its admins create workspaces.
    pub admins_only: bool,
    /// This person may create one now.
    pub may_create: bool,
}
