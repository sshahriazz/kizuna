//! Directory's commands and replies: workspaces and invites.

use super::{Command, Reply};
use crate::backend::{Invite, Workspace, WorkspaceId, WorkspaceKind, WorkspacePolicy};

/// What the app asks the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectoryCommand {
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
}

/// The directory's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectoryReply {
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

impl From<DirectoryCommand> for Command {
    fn from(command: DirectoryCommand) -> Self {
        Self::Directory(command)
    }
}

impl From<DirectoryReply> for Reply {
    fn from(reply: DirectoryReply) -> Self {
        Self::Directory(reply)
    }
}
