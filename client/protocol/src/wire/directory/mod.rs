//! The directory on the wire: workspaces (slices 4.1, 4.4, 4.6) here;
//! members, leaving and kicking (7.4, 4.3, 4.5: `members`), invites (4.2,
//! 4.7: `invites`) and Discover (4.8: `discover`) in their own files.
//! This file routes each command, answer and push to its file.

mod discover;
mod invites;
mod members;

use kizuna_client_core::backend::{
    ChannelRef, DirectoryCommand, DirectoryReply, IdError, Push, Workspace, WorkspaceAbout,
    WorkspaceChange, WorkspaceKind, WorkspacePolicy, WorkspaceVisibility,
};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::{Any, Message as _};

use super::ids::{all, id, ids, optional_id};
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
                kind: kind_to_wire(*kind).into(),
            },
        ),
        DirectoryCommand::UpdateWorkspace(change) => {
            Request::new(directory::UPDATE_WORKSPACE, &update(change))
        }
        DirectoryCommand::TransferOwnership { workspace, to } => Request::new(
            directory::TRANSFER_OWNERSHIP,
            &directory::TransferOwnership {
                workspace_id: workspace.to_wire(),
                principal_id: to.to_wire(),
            },
        ),
        DirectoryCommand::ReorderWorkspaces { order } => Request::new(
            directory::REORDER_WORKSPACES,
            &directory::ReorderWorkspaces {
                workspace_ids: super::ids::to_wire(order),
            },
        ),
        DirectoryCommand::LeaveWorkspace { workspace } => members::leave(*workspace),
        DirectoryCommand::KickMember {
            workspace,
            person,
            reason,
        } => members::kick(*workspace, *person, reason),
        DirectoryCommand::FetchMembers(query) => members::fetch(query),
        DirectoryCommand::CreateInvite {
            workspace,
            expires_in_s,
            max_uses,
        } => invites::create(*workspace, *expires_in_s, *max_uses),
        DirectoryCommand::FetchInvites { workspace } => invites::fetch(*workspace),
        DirectoryCommand::RevokeInvite { workspace, code } => invites::revoke(*workspace, code),
        DirectoryCommand::AcceptInvite { code } => invites::accept(code),
        DirectoryCommand::InviteMembers { workspace, people } => {
            invites::invite_members(*workspace, people)
        }
        DirectoryCommand::FetchMyInvites => invites::fetch_mine(),
        DirectoryCommand::DeclineInvite { code } => invites::decline(code),
        DirectoryCommand::DiscoverWorkspaces(query) => discover::search(query),
        DirectoryCommand::PreviewWorkspace { workspace } => discover::preview(*workspace),
        DirectoryCommand::JoinWorkspace { workspace } => discover::join(*workspace),
        DirectoryCommand::SetDiscoverHidden { workspace, hidden } => {
            discover::set_hidden(*workspace, *hidden)
        }
        DirectoryCommand::FetchDiscoverHidden { before, limit } => {
            discover::fetch_hidden(*before, *limit)
        }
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
        DirectoryCommand::UpdateWorkspace(_) | DirectoryCommand::TransferOwnership { .. } => {
            let now: directory::Workspace = decode(any, directory::WORKSPACE_TYPE)?;
            DirectoryReply::WorkspaceUpdated(workspace(now)?)
        }
        DirectoryCommand::ReorderWorkspaces { .. } => {
            let order: directory::WorkspaceOrder = decode(any, directory::WORKSPACE_ORDER_TYPE)?;
            DirectoryReply::WorkspaceOrder(ids(&order.workspace_ids)?)
        }
        DirectoryCommand::LeaveWorkspace { .. } | DirectoryCommand::KickMember { .. } => {
            members::left(any)?
        }
        DirectoryCommand::FetchMembers(_) => members::page(any)?,
        DirectoryCommand::CreateInvite { .. } | DirectoryCommand::RevokeInvite { .. } => {
            invites::one(any)?
        }
        DirectoryCommand::FetchInvites { .. } => invites::links(any)?,
        DirectoryCommand::AcceptInvite { .. } | DirectoryCommand::JoinWorkspace { .. } => {
            invites::joined(any)?
        }
        DirectoryCommand::InviteMembers { .. } => invites::sent(any)?,
        DirectoryCommand::FetchMyInvites | DirectoryCommand::DeclineInvite { .. } => {
            invites::mine(any)?
        }
        DirectoryCommand::DiscoverWorkspaces(_) => discover::found(any)?,
        DirectoryCommand::PreviewWorkspace { .. } => discover::previewed(any)?,
        DirectoryCommand::SetDiscoverHidden { .. } => discover::hidden_set(any)?,
        DirectoryCommand::FetchDiscoverHidden { .. } => discover::hidden(any)?,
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
        directory::WORKSPACE_UPDATED => directory::WorkspaceUpdated::decode(payload)
            .ok()
            .and_then(|u| u.workspace)
            .map(workspace)
            .transpose()?
            .map(Push::WorkspaceUpdated),
        directory::WORKSPACES_REORDERED => match directory::WorkspaceOrder::decode(payload) {
            Ok(order) => Some(Push::WorkspacesReordered(ids(&order.workspace_ids)?)),
            Err(_) => None,
        },
        directory::MEMBER_LEFT => members::pushed_left(payload)?,
        directory::MEMBER_JOINED | directory::INVITE_RECEIVED => invites::push(kind, payload)?,
        _ => None,
    })
}

/// A workspace's kind as the contract has it.
fn kind_to_wire(kind: WorkspaceKind) -> directory::Kind {
    match kind {
        WorkspaceKind::Team => directory::Kind::Team,
        WorkspaceKind::Community => directory::Kind::Community,
    }
}

/// A workspace's kind as the app keeps it (unspecified is a team).
fn kind_of(kind: directory::Kind) -> WorkspaceKind {
    match kind {
        directory::Kind::Community => WorkspaceKind::Community,
        directory::Kind::Team | directory::Kind::Unspecified => WorkspaceKind::Team,
    }
}

/// A settings change as the contract has it.
fn update(change: &WorkspaceChange) -> directory::UpdateWorkspace {
    directory::UpdateWorkspace {
        workspace_id: change.workspace.to_wire(),
        name: change.name.clone(),
        description: change.description.clone(),
        icon_colour: change.icon_colour.flatten(),
        clear_icon_colour: change.icon_colour == Some(None),
        default_channel_id: optional_id(change.default_channel),
        visibility: change.visibility.map(|v| {
            match v {
                WorkspaceVisibility::Private => directory::Visibility::Private,
                WorkspaceVisibility::Public => directory::Visibility::Public,
            }
            .into()
        }),
        category: change.category.map(Into::into),
        language: change.language.clone(),
        icon_id: change
            .icon
            .flatten()
            .map(|i| i.to_wire())
            .unwrap_or_default(),
        clear_icon: change.icon == Some(None),
        ..directory::UpdateWorkspace::default()
    }
}

/// A workspace as the app keeps it.
fn workspace(w: directory::Workspace) -> Result<Workspace, IdError> {
    let visibility = match w.visibility() {
        directory::Visibility::Public => WorkspaceVisibility::Public,
        directory::Visibility::Private | directory::Visibility::Unspecified => {
            WorkspaceVisibility::Private
        }
    };
    let (kind, category) = (kind_of(w.kind()), w.category());
    let default_channel = match w.default_channel {
        Some(c) => Some(ChannelRef {
            id: id(&c.id)?,
            name: c.name,
        }),
        None => None,
    };
    Ok(Workspace {
        visibility,
        kind,
        id: id(&w.id)?,
        owner_id: id(&w.owner_id)?,
        default_channel,
        about: WorkspaceAbout {
            category,
            description: w.description,
            icon_colour: w.icon_colour,
            language: w.language,
            icon: super::ids::maybe_id(&w.icon_id)?,
        },
        slug: w.slug,
        name: w.name,
        member_count: w.member_count,
        created_at_ms: w.created_at_ms,
        joined_at_ms: w.me.map_or(0, |m| m.joined_at_ms),
    })
}
