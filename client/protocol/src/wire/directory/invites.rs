//! Invites on the wire: invite links (slice 4.2) and personal invites
//! (4.7). `mod.rs` routes here.

use kizuna_client_core::backend::{
    DirectoryReply, IdError, Invite, InvitesSent, PersonId, PersonalInvite, Push, WorkspaceId,
};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::{Any, Message as _};

use super::super::ids::{all, id, ids, to_wire};
use super::super::{Fault, Request, decode};
use super::{kind_of, workspace};

pub(super) fn create(workspace: WorkspaceId, expires_in_s: u32, max_uses: u32) -> Request {
    Request::new(
        directory::CREATE_INVITE,
        &directory::CreateInvite {
            workspace_id: workspace.to_wire(),
            expires_in_s,
            max_uses,
        },
    )
}

pub(super) fn fetch(workspace: WorkspaceId) -> Request {
    Request::new(
        directory::FETCH_INVITES,
        &directory::FetchInvites {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn revoke(workspace: WorkspaceId, code: &str) -> Request {
    Request::new(
        directory::REVOKE_INVITE,
        &directory::RevokeInvite {
            workspace_id: workspace.to_wire(),
            code: code.to_owned(),
        },
    )
}

pub(super) fn accept(code: &str) -> Request {
    Request::new(
        directory::ACCEPT_INVITE,
        &directory::AcceptInvite {
            code: code.to_owned(),
        },
    )
}

pub(super) fn invite_members(workspace: WorkspaceId, people: &[PersonId]) -> Request {
    Request::new(
        directory::INVITE_MEMBERS,
        &directory::InviteMembers {
            workspace_id: workspace.to_wire(),
            principal_ids: to_wire(people),
        },
    )
}

pub(super) fn fetch_mine() -> Request {
    Request::new(directory::FETCH_MY_INVITES, &directory::FetchMyInvites {})
}

pub(super) fn decline(code: &str) -> Request {
    Request::new(
        directory::DECLINE_INVITE,
        &directory::DeclineInvite {
            code: code.to_owned(),
        },
    )
}

/// The answer to making or revoking an invite link.
pub(super) fn one(any: &Any) -> Result<DirectoryReply, Fault> {
    let one: directory::Invite = decode(any, directory::INVITE_TYPE)?;
    Ok(DirectoryReply::Invite(invite(one)?))
}

/// A workspace's invite links.
pub(super) fn links(any: &Any) -> Result<DirectoryReply, Fault> {
    let list: directory::Invites = decode(any, directory::INVITES_TYPE)?;
    Ok(DirectoryReply::Invites(all(list.invites, invite)?))
}

/// The workspace joined, by invite or from Discover.
pub(super) fn joined(any: &Any) -> Result<DirectoryReply, Fault> {
    let joined: directory::Workspace = decode(any, directory::WORKSPACE_TYPE)?;
    Ok(DirectoryReply::Joined(workspace(joined)?))
}

/// What became of each person invited.
pub(super) fn sent(any: &Any) -> Result<DirectoryReply, Fault> {
    let sent: directory::InvitesSent = decode(any, directory::INVITES_SENT_TYPE)?;
    Ok(DirectoryReply::InvitesSent(InvitesSent {
        invited: ids(&sent.invited)?,
        members: ids(&sent.members)?,
        invited_before: ids(&sent.invited_before)?,
        not_invited: ids(&sent.not_invited)?,
    }))
}

/// The invites to you (what's left, after declining one).
pub(super) fn mine(any: &Any) -> Result<DirectoryReply, Fault> {
    let mine: directory::MyInvites = decode(any, directory::MY_INVITES_TYPE)?;
    Ok(DirectoryReply::MyInvites(all(mine.invites, personal)?))
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        directory::MEMBER_JOINED => directory::MemberJoined::decode(payload)
            .ok()
            .and_then(|j| j.workspace)
            .map(workspace)
            .transpose()?
            .map(Push::WorkspaceJoined),
        directory::INVITE_RECEIVED => match directory::PersonalInvite::decode(payload) {
            Ok(invite) => Some(Push::InviteReceived(personal(invite)?)),
            Err(_) => None,
        },
        _ => None,
    })
}

/// An invite link as the app keeps it.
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

/// An invite to you as the app keeps it (0: it never runs out).
fn personal(i: directory::PersonalInvite) -> Result<PersonalInvite, IdError> {
    Ok(PersonalInvite {
        workspace: id(&i.workspace_id)?,
        invited_by: id(&i.invited_by)?,
        kind: kind_of(i.kind()),
        expires_at_ms: (i.expires_at_ms > 0).then_some(i.expires_at_ms),
        member_count: i.member_count,
        icon_colour: i.icon_colour,
        created_at_ms: i.created_at_ms,
        code: i.code,
        workspace_name: i.workspace_name,
        invited_by_name: i.invited_by_name,
    })
}
