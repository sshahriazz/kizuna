//! Roles and grants on the wire (slice 10.1). `mod.rs` routes here.

use kizuna_client_core::backend::access::ends;
use kizuna_client_core::backend::{
    HeldRole, IdError, MemberRoles, PersonId, Role, RoleChange, RoleDeleted, RoleDraft, RoleId,
    Roles, Subject, WorkspaceGrant, WorkspaceId,
};
use kizuna_contract_access::{self as access, roles as editor};
use kizuna_contract_envelope::Any;

use super::super::ids::{all, id, to_wire};
use super::super::{Fault, Request, decode};
use super::{subject, who};

pub(super) fn fetch(workspace: WorkspaceId) -> Request {
    Request::new(
        access::FETCH_ROLES,
        &access::FetchRoles {
            workspace_id: workspace.to_wire(),
        },
    )
}

/// A colour as the contract carries it (one past its range is refused
/// there, as here).
fn colour(c: u32) -> i32 {
    i32::try_from(c).unwrap_or(-1)
}

pub(super) fn create(draft: &RoleDraft) -> Request {
    Request::new(
        editor::CREATE_ROLE,
        &editor::CreateRole {
            workspace_id: draft.workspace.to_wire(),
            name: draft.name.clone(),
            colour: draft.colour.map(colour),
            mentionable: draft.mentionable,
            hoist: draft.hoist,
        },
    )
}

pub(super) fn update(change: &RoleChange) -> Request {
    Request::new(
        editor::UPDATE_ROLE,
        &editor::UpdateRole {
            role_id: change.role.to_wire(),
            name: change.name.clone(),
            colour: change.colour.flatten().map(colour),
            clear_colour: change.colour == Some(None),
            mentionable: change.mentionable,
            hoist: change.hoist,
        },
    )
}

pub(super) fn reorder(workspace: WorkspaceId, order: &[RoleId]) -> Request {
    Request::new(
        editor::REORDER_ROLES,
        &editor::ReorderRoles {
            workspace_id: workspace.to_wire(),
            role_ids: to_wire(order),
        },
    )
}

pub(super) fn delete(role: RoleId) -> Request {
    Request::new(
        editor::DELETE_ROLE,
        &editor::DeleteRole {
            role_id: role.to_wire(),
        },
    )
}

pub(super) fn set_held(workspace: WorkspaceId, person: PersonId, held: &[HeldRole]) -> Request {
    Request::new(
        editor::SET_MEMBER_ROLES,
        &editor::SetMemberRoles {
            workspace_id: workspace.to_wire(),
            principal_id: person.to_wire(),
            roles: held
                .iter()
                .map(|h| editor::HeldRole {
                    role_id: h.role.to_wire(),
                    until_ms: h.until_ms.unwrap_or(0),
                })
                .collect(),
        },
    )
}

pub(super) fn grant(grant: &WorkspaceGrant) -> Request {
    let (role_id, principal_id) = who(grant.to);
    Request::new(
        editor::GRANT,
        &editor::Grant {
            workspace_id: grant.workspace.to_wire(),
            capability: grant.capability.clone(),
            role_id,
            principal_id,
            until_ms: grant.until_ms.unwrap_or(0),
        },
    )
}

pub(super) fn revoke(workspace: WorkspaceId, capability: &str, from: Subject) -> Request {
    let (role_id, principal_id) = who(from);
    Request::new(
        editor::REVOKE,
        &editor::Revoke {
            workspace_id: workspace.to_wire(),
            capability: capability.to_owned(),
            role_id,
            principal_id,
        },
    )
}

/// `access.fetch_roles` and `reorder_roles` answer with every role, of
/// the workspace asked about.
pub(super) fn roles(workspace: WorkspaceId, any: &Any) -> Result<Roles, Fault> {
    let r: access::Roles = decode(any, access::ROLES_TYPE)?;
    let mut roles = Roles {
        workspace,
        roles: all(r.roles, role)?,
        grants: all(r.grants, grant_of)?,
        my_position: r.my_position,
    };
    roles.sort();
    Ok(roles)
}

pub(super) fn one(any: &Any) -> Result<Role, Fault> {
    let r: access::Role = decode(any, editor::ROLE_TYPE)?;
    Ok(role(r)?)
}

pub(super) fn deleted(any: &Any) -> Result<RoleDeleted, Fault> {
    let d: editor::RoleDeleted = decode(any, editor::ROLE_DELETED_TYPE)?;
    Ok(role_deleted(d)?)
}

pub(super) fn held_by(any: &Any) -> Result<MemberRoles, Fault> {
    let m: editor::MemberRoles = decode(any, editor::MEMBER_ROLES_TYPE)?;
    Ok(member_roles(m)?)
}

pub(super) fn granted(any: &Any) -> Result<WorkspaceGrant, Fault> {
    let g: editor::WorkspaceGrant = decode(any, editor::WORKSPACE_GRANT_TYPE)?;
    Ok(grant_of(g)?)
}

/// A role as the app keeps it (a colour past the contract's range: none).
pub(super) fn role(r: access::Role) -> Result<Role, IdError> {
    Ok(Role {
        id: id(&r.id)?,
        workspace: id(&r.workspace_id)?,
        colour: r.colour.and_then(|c| u32::try_from(c).ok()),
        name: r.name,
        position: r.position,
        is_base: r.is_base,
        hoist: r.hoist,
        mentionable: r.mentionable,
        member_count: r.member_count,
    })
}

pub(super) fn role_deleted(d: editor::RoleDeleted) -> Result<RoleDeleted, IdError> {
    Ok(RoleDeleted {
        workspace: id(&d.workspace_id)?,
        role: id(&d.role_id)?,
    })
}

pub(super) fn member_roles(m: editor::MemberRoles) -> Result<MemberRoles, IdError> {
    Ok(MemberRoles {
        workspace: id(&m.workspace_id)?,
        person: id(&m.principal_id)?,
        roles: all(m.roles, |h| {
            Ok(HeldRole {
                role: id(&h.role_id)?,
                until_ms: ends(h.until_ms),
            })
        })?,
    })
}

/// A grant as the app keeps it (to a role, or else a person).
pub(super) fn grant_of(g: editor::WorkspaceGrant) -> Result<WorkspaceGrant, IdError> {
    Ok(WorkspaceGrant {
        workspace: id(&g.workspace_id)?,
        to: subject(&g.role_id, &g.principal_id)?,
        capability: g.capability,
        until_ms: ends(g.until_ms),
    })
}
