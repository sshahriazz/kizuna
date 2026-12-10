//! Directory's commands and replies: workspaces, their members, invites
//! and Discover.

use super::{Command, Reply};
use crate::backend::{
    DiscoverListing, DiscoverQuery, HiddenListing, Invite, InvitesSent, MemberLeft, MemberPage,
    MemberQuery, PersonId, PersonalInvite, Workspace, WorkspaceChange, WorkspaceId, WorkspaceKind,
    WorkspacePolicy, WorkspacePreview,
};

/// What the app asks the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectoryCommand {
    /// The person's workspaces and whether they may create one
    /// (`directory.fetch_my_workspaces`, slice 4.1).
    FetchMyWorkspaces,
    /// Make a workspace the person owns (`directory.create_workspace`).
    CreateWorkspace { name: String, kind: WorkspaceKind },
    /// Change a workspace's settings (`directory.update_workspace`, slice
    /// 4.6); the answer is the workspace, now.
    UpdateWorkspace(WorkspaceChange),
    /// The owner hands `workspace` to `to`, a member who may manage it
    /// (`directory.transfer_ownership`, slice 4.6).
    TransferOwnership {
        workspace: WorkspaceId,
        to: PersonId,
    },
    /// The rail's order (`directory.reorder_workspaces`, slice 4.4): the
    /// person's workspaces in the order wanted; the answer is all of them
    /// in rail order.
    ReorderWorkspaces { order: Vec<WorkspaceId> },
    /// Leave `workspace` (`directory.leave_workspace`, slice 4.5; not its
    /// owner).
    LeaveWorkspace { workspace: WorkspaceId },
    /// Remove `person` from `workspace` (`directory.kick_member`), with a
    /// reason they are shown (may be empty).
    KickMember {
        workspace: WorkspaceId,
        person: PersonId,
        reason: String,
    },
    /// A page of a workspace's members (`directory.fetch_members`, slices
    /// 7.4 and 4.3).
    FetchMembers(MemberQuery),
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
    /// Invite these people, each with a personal invite
    /// (`directory.invite_members`, slice 4.7).
    InviteMembers {
        workspace: WorkspaceId,
        people: Vec<PersonId>,
    },
    /// The invites to you (`directory.fetch_my_invites`).
    FetchMyInvites,
    /// Turn down an invite to you (`directory.decline_invite`); the answer
    /// is what's left.
    DeclineInvite { code: String },
    /// The communities listed on Discover (`directory.discover_workspaces`,
    /// slice 4.8).
    DiscoverWorkspaces(DiscoverQuery),
    /// What a listed community shows a stranger
    /// (`directory.preview_workspace`).
    PreviewWorkspace { workspace: WorkspaceId },
    /// Join a listed community without an invite
    /// (`directory.join_workspace`).
    JoinWorkspace { workspace: WorkspaceId },
    /// Hide a community from Discover, or list it again
    /// (`directory.set_discover_hidden`; a server admin).
    SetDiscoverHidden {
        workspace: WorkspaceId,
        hidden: bool,
    },
    /// The communities hidden from Discover, the most recently hidden
    /// first (`directory.fetch_discover_hidden`; a server admin), after
    /// `before` (the last page's last: when it was hidden and its id).
    FetchDiscoverHidden {
        before: Option<(i64, WorkspaceId)>,
        limit: u32,
    },
}

/// The directory's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectoryReply {
    /// The person's workspaces, in rail order, and the policy.
    MyWorkspaces {
        workspaces: Vec<Workspace>,
        policy: WorkspacePolicy,
    },
    /// The workspace just made.
    WorkspaceCreated(Workspace),
    /// The workspace changed (or handed over), as the person sees it.
    WorkspaceUpdated(Workspace),
    /// The person's workspaces in rail order.
    WorkspaceOrder(Vec<WorkspaceId>),
    /// Someone left (you) or was kicked.
    Left(MemberLeft),
    /// A page of members.
    Members(MemberPage),
    /// The invite just made, or just revoked.
    Invite(Invite),
    /// A workspace's invites that still work, newest first.
    Invites(Vec<Invite>),
    /// What became of each person invited.
    InvitesSent(InvitesSent),
    /// The invites to you that you can still accept, newest first.
    MyInvites(Vec<PersonalInvite>),
    /// The workspace joined (or already in).
    Joined(Workspace),
    /// A page of listed communities, and how many match in all.
    Discovered {
        listings: Vec<DiscoverListing>,
        total: u32,
    },
    /// A listed community, as a stranger sees it.
    Preview(WorkspacePreview),
    /// A community hidden from Discover, or listed again.
    DiscoverHidden {
        workspace: WorkspaceId,
        hidden: bool,
    },
    /// A page of hidden communities; `more` after it.
    Hidden {
        listings: Vec<HiddenListing>,
        more: bool,
    },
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
