//! Members on the wire: the member list (slices 7.4 and 4.3), leaving
//! (4.5) and kicking. `mod.rs` routes here.

use kizuna_client_core::backend::{
    DirectoryReply, IdError, Member, MemberGroup, MemberLeft, MemberPage, MemberQuery, PersonId,
    Push, WorkspaceId,
};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::{Any, Message as _};

use super::super::ids::{all, id, ids, maybe_id, to_wire};
use super::super::{Fault, Request, decode};

pub(super) fn leave(workspace: WorkspaceId) -> Request {
    Request::new(
        directory::LEAVE_WORKSPACE,
        &directory::LeaveWorkspace {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn kick(workspace: WorkspaceId, person: PersonId, reason: &str) -> Request {
    Request::new(
        directory::KICK_MEMBER,
        &directory::KickMember {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
            reason: reason.to_owned(),
        },
    )
}

pub(super) fn fetch(query: &MemberQuery) -> Request {
    Request::new(
        directory::FETCH_MEMBERS,
        &directory::FetchMembers {
            workspace_id: query.workspace.to_wire(),
            query: query.query.clone(),
            offset: query.offset,
            limit: query.limit,
            principal_ids: to_wire(&query.people),
            by_group: query.by_group,
            capability: query.capability.clone(),
        },
    )
}

/// The answer to a member-list query.
pub(super) fn page(any: &Any) -> Result<DirectoryReply, Fault> {
    let page: directory::Members = decode(any, directory::MEMBERS_TYPE)?;
    Ok(DirectoryReply::Members(MemberPage {
        members: all(page.members, member)?,
        total: page.total,
        groups: all(page.groups, group)?,
    }))
}

/// The answer to leaving or kicking.
pub(super) fn left(any: &Any) -> Result<DirectoryReply, Fault> {
    let left: directory::MemberLeft = decode(any, directory::MEMBER_LEFT_TYPE)?;
    Ok(DirectoryReply::Left(member_left(left)?))
}

/// `directory.member_left`: you left, or were removed, from another
/// session or by someone else.
pub(super) fn pushed_left(payload: &[u8]) -> Result<Option<Push>, IdError> {
    match directory::MemberLeft::decode(payload) {
        Ok(left) => Ok(Some(Push::MemberLeft(member_left(left)?))),
        Err(_) => Ok(None),
    }
}

/// A member as the app keeps it (0 times are "never").
fn member(m: directory::Member) -> Result<Member, IdError> {
    Ok(Member {
        person: id(&m.principal_id)?,
        roles: ids(&m.role_ids)?,
        role_until_ms: ends(&m.role_ids, &m.role_until_ms),
        group: maybe_id(&m.group_role_id)?,
        timed_out_until_ms: (m.timed_out_until_ms > 0).then_some(m.timed_out_until_ms),
        rules_agreed_at_ms: (m.rules_agreed_at_ms > 0).then_some(m.rules_agreed_at_ms),
        awaiting_rules: m.awaiting_rules,
        joined_at_ms: m.joined_at_ms,
        username: m.username,
        display_name: m.display_name,
        nickname: m.nickname,
    })
}

/// When each role ends (0: for good), if the server said for every one;
/// a server from before O8 sends none.
fn ends(roles: &[Vec<u8>], ends: &[i64]) -> Option<Vec<Option<i64>>> {
    (ends.len() == roles.len()).then(|| ends.iter().map(|&e| (e > 0).then_some(e)).collect())
}

/// One group's count in a grouped page (no role: the rest).
fn group(g: directory::MemberGroup) -> Result<MemberGroup, IdError> {
    Ok(MemberGroup {
        role: maybe_id(&g.role_id)?,
        total: g.total,
    })
}

/// A departure as the app keeps it (a negative count reads as 0).
fn member_left(m: directory::MemberLeft) -> Result<MemberLeft, IdError> {
    Ok(MemberLeft {
        workspace: id(&m.workspace_id)?,
        person: id(&m.principal_id)?,
        departure: m.departure(),
        member_count: u32::try_from(m.member_count).unwrap_or(0),
        reason: m.reason,
    })
}
