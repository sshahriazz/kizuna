//! The directory on the wire: workspaces (slice 4.1) and invites (4.2).

use kizuna_client_core::backend::{
    ChannelRef, DirectoryCommand, DirectoryReply, IdError, Invite, Push, Workspace, WorkspaceKind,
    WorkspacePolicy, WorkspaceVisibility,
};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::{Any, Message as _};

use super::ids::{all, id};
use super::{Fault, Request, decode};

pub(super) fn request(command: &DirectoryCommand) -> Request {
    match command {
        DirectoryCommand::FetchMyWorkspaces => Request::new(
            directory::FETCH_MY_WORKSPACES,
            &directory::FetchMyWorkspaces {},
        ),
        DirectoryCommand::CreateWorkspace { name, kind } => Request::new(
            directory::CREATE_WORKSPACE,
            &directory::CreateWorkspace {
                name: name.clone(),
                kind: match kind {
                    WorkspaceKind::Team => directory::Kind::Team,
                    WorkspaceKind::Community => directory::Kind::Community,
                }
                .into(),
            },
        ),
        DirectoryCommand::CreateInvite {
            workspace,
            expires_in_s,
            max_uses,
        } => Request::new(
            directory::CREATE_INVITE,
            &directory::CreateInvite {
                workspace_id: workspace.to_wire(),
                expires_in_s: *expires_in_s,
                max_uses: *max_uses,
            },
        ),
        DirectoryCommand::FetchInvites { workspace } => Request::new(
            directory::FETCH_INVITES,
            &directory::FetchInvites {
                workspace_id: workspace.to_wire(),
            },
        ),
        DirectoryCommand::RevokeInvite { workspace, code } => Request::new(
            directory::REVOKE_INVITE,
            &directory::RevokeInvite {
                workspace_id: workspace.to_wire(),
                code: code.clone(),
            },
        ),
        DirectoryCommand::AcceptInvite { code } => Request::new(
            directory::ACCEPT_INVITE,
            &directory::AcceptInvite { code: code.clone() },
        ),
    }
}

/// Every directory command is the server's.
pub(super) fn on_server(command: &DirectoryCommand) -> bool {
    match command {
        DirectoryCommand::FetchMyWorkspaces
        | DirectoryCommand::CreateWorkspace { .. }
        | DirectoryCommand::CreateInvite { .. }
        | DirectoryCommand::FetchInvites { .. }
        | DirectoryCommand::RevokeInvite { .. }
        | DirectoryCommand::AcceptInvite { .. } => true,
    }
}

pub(super) fn reply(command: &DirectoryCommand, any: &Any) -> Result<DirectoryReply, Fault> {
    Ok(match command {
        DirectoryCommand::FetchMyWorkspaces => {
            let mine: directory::MyWorkspaces = decode(any, directory::MY_WORKSPACES_TYPE)?;
            // No policy: the server didn't say, so nobody may.
            let policy = mine.policy.unwrap_or_default();
            DirectoryReply::MyWorkspaces {
                policy: WorkspacePolicy {
                    admins_only: policy.workspace_creation()
                        != directory::WorkspaceCreation::Everyone,
                    may_create: policy.may_create_workspaces,
                },
                workspaces: all(mine.workspaces, workspace)?,
            }
        }
        DirectoryCommand::CreateWorkspace { .. } => {
            let made: directory::Workspace = decode(any, directory::WORKSPACE_TYPE)?;
            DirectoryReply::WorkspaceCreated(workspace(made)?)
        }
        DirectoryCommand::CreateInvite { .. } | DirectoryCommand::RevokeInvite { .. } => {
            let one: directory::Invite = decode(any, directory::INVITE_TYPE)?;
            DirectoryReply::Invite(invite(one)?)
        }
        DirectoryCommand::FetchInvites { .. } => {
            let list: directory::Invites = decode(any, directory::INVITES_TYPE)?;
            DirectoryReply::Invites(all(list.invites, invite)?)
        }
        DirectoryCommand::AcceptInvite { .. } => {
            let joined: directory::Workspace = decode(any, directory::WORKSPACE_TYPE)?;
            DirectoryReply::Joined(workspace(joined)?)
        }
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        directory::WORKSPACE_CREATED => directory::WorkspaceCreated::decode(payload)
            .ok()
            .and_then(|c| c.workspace)
            .map(workspace)
            .transpose()?
            .map(Push::WorkspaceCreated),
        directory::MEMBER_JOINED => directory::MemberJoined::decode(payload)
            .ok()
            .and_then(|j| j.workspace)
            .map(workspace)
            .transpose()?
            .map(Push::WorkspaceJoined),
        _ => None,
    })
}

/// An invite as the app keeps it.
fn invite(i: directory::Invite) -> Result<Invite, IdError> {
    Ok(Invite {
        workspace_id: id(&i.workspace_id)?,
        created_by: id(&i.created_by)?,
        created_by_name: i.created_by_name,
        uses: i.uses,
        max_uses: (i.max_uses > 0).then_some(i.max_uses),
        expires_at_ms: (i.expires_at_ms > 0).then_some(i.expires_at_ms),
        created_at_ms: i.created_at_ms,
        revoked: i.revoked_at_ms > 0,
        code: i.code,
    })
}

/// A workspace as the app keeps it.
fn workspace(w: directory::Workspace) -> Result<Workspace, IdError> {
    let visibility = match w.visibility() {
        directory::Visibility::Public => WorkspaceVisibility::Public,
        directory::Visibility::Private | directory::Visibility::Unspecified => {
            WorkspaceVisibility::Private
        }
    };
    let kind = match w.kind() {
        directory::Kind::Community => WorkspaceKind::Community,
        directory::Kind::Team | directory::Kind::Unspecified => WorkspaceKind::Team,
    };
    let default_channel = match w.default_channel {
        Some(c) => Some(ChannelRef {
            id: id(&c.id)?,
            name: c.name,
        }),
        None => None,
    };
    Ok(Workspace {
        visibility,
        id: id(&w.id)?,
        kind,
        owner_id: id(&w.owner_id)?,
        default_channel,
        slug: w.slug,
        name: w.name,
        member_count: w.member_count,
        created_at_ms: w.created_at_ms,
        joined_at_ms: w.me.map_or(0, |m| m.joined_at_ms),
    })
}
