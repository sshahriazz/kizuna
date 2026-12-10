//! Access's commands about roles (C20): a workspace's roles, and making,
//! changing, ordering and deleting them (who holds them and what they may
//! do: [`super::role_grants`]). And what the other access scenarios
//! share: the roles, the person's permissions, the hint that they
//! changed.

use kizuna_client_core::backend::access::CAPABILITIES;
use kizuna_client_core::backend::{
    AccessCommand, AccessPush, AccessReply, EffectivePermissions, ErrorCode, Push, Role,
    RoleChange, RoleDeleted, RoleDraft, RoleId, Roles, Subject, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_access::{self as access, roles};

use super::{create, joined_theirs, unknown, why};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_roles",
        covers: &[access::FETCH_ROLES],
        run: fetch_roles,
    },
    Scenario {
        name: "create_role",
        covers: &[roles::CREATE_ROLE],
        run: create_role,
    },
    Scenario {
        name: "update_role",
        covers: &[roles::UPDATE_ROLE],
        run: update_role,
    },
    Scenario {
        name: "reorder_roles",
        covers: &[roles::REORDER_ROLES],
        run: reorder_roles,
    },
    Scenario {
        name: "delete_role",
        covers: &[roles::DELETE_ROLE],
        run: delete_role,
    },
];

/// What a team's members may do (the server's template), in the
/// contract's order of capabilities.
const TEAM_MEMBER: [&str; 4] = [
    "create_channels",
    "pin_messages",
    "mention_everyone",
    "manage_invites",
];

/// `workspace`'s roles, as the person reads them.
pub(super) fn roles_of(w: &mut dyn World, workspace: WorkspaceId) -> Result<Roles, Failure> {
    let got = w.me().access(AccessCommand::FetchRoles { workspace })?;
    Ok(want!(got, AccessReply::Roles(r) => r))
}

/// The role named `name` among `all`.
pub(super) fn role_named(all: &Roles, name: &str) -> Result<RoleId, Failure> {
    all.roles
        .iter()
        .find(|r| r.name == name)
        .map(|r| r.id)
        .ok_or_else(|| Failure::new(format!("no role {name} in {all:?}")))
}

/// What the person may do in `workspace`, as the server works it out.
pub(super) fn permissions(
    w: &mut dyn World,
    workspace: WorkspaceId,
) -> Result<EffectivePermissions, Failure> {
    let got = w
        .me()
        .access(AccessCommand::FetchEffectivePermissions { workspace })?;
    Ok(want!(got, AccessReply::Permissions(p) => p))
}

/// The person hears that what they may do in `workspace` may have changed
/// (on every session of theirs, once access has the change).
pub(super) fn permissions_changed(
    w: &mut dyn World,
    workspace: WorkspaceId,
) -> Result<(), Failure> {
    w.me()
        .expect_push("access.permissions_changed", |p| match p {
            Push::Access(AccessPush::PermissionsChanged { workspace: x }) if *x == workspace => {
                Some(())
            }
            _ => None,
        })
}

/// `roles`' names and places, most senior first.
fn ranks(all: &Roles) -> Vec<(&str, i32)> {
    all.roles
        .iter()
        .map(|r| (r.name.as_str(), r.position))
        .collect()
}

/// A plain new role named `name` in `workspace`.
fn draft(workspace: WorkspaceId, name: &str) -> RoleDraft {
    RoleDraft {
        workspace,
        name: name.into(),
        colour: None,
        mentionable: false,
        hoist: false,
    }
}

/// The person makes `draft`: the role.
fn made(w: &mut dyn World, draft: RoleDraft) -> Result<Role, Failure> {
    let got = w.me().access(AccessCommand::CreateRole(draft))?;
    Ok(want!(got, AccessReply::Role(r) => r))
}

fn fetch_roles(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let all = roles_of(w, team.id)?;
    same!(
        all.roles
            .iter()
            .map(|r| (
                r.name.as_str(),
                r.position,
                r.is_base,
                r.colour,
                r.hoist,
                r.mentionable
            ))
            .collect::<Vec<_>>(),
        vec![
            ("Admin", 2, false, Some(0x00E5_484D), true, false),
            ("Moderator", 1, false, Some(0x0030_A46C), true, true),
            ("Member", 0, true, None, false, false),
        ],
        "the three a workspace starts with, most senior first"
    );
    same!(
        (all.workspace, all.my_position),
        (team.id, roles::OWNER_POSITION),
        "the owner stands above them all"
    );
    let (admin, moderator, member) = (
        role_named(&all, "Admin")?,
        role_named(&all, "Moderator")?,
        role_named(&all, "Member")?,
    );
    same!(
        all.granted(Subject::Role(admin)),
        CAPABILITIES.to_vec(),
        "Admins may do anything (the contract's names, the server's)"
    );
    same!(
        all.granted(Subject::Role(moderator)),
        vec![
            "manage_messages",
            "pin_messages",
            "kick_members",
            "ban_members",
            "timeout_members",
            "view_audit_log"
        ],
        "Moderators keep the peace"
    );
    same!(
        all.granted(Subject::Role(member)),
        TEAM_MEMBER.to_vec(),
        "a team's members build it"
    );
    // A member of someone else's community stands with its members, who
    // may only invite.
    let theirs = joined_theirs(w, WorkspaceKind::Community)?;
    let them = roles_of(w, theirs.id)?;
    let base = role_named(&them, "Member")?;
    same!(
        (them.my_position, them.granted(Subject::Role(base))),
        (0, vec!["manage_invites"]),
        "a community's member"
    );
    w.me().refused(
        AccessCommand::FetchRoles {
            workspace: unknown(),
        },
        ErrorCode::Forbidden,
        access::NOT_A_MEMBER,
    )
}

fn create_role(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    // The contract's rules first: the name, then the colour.
    w.me().refused(
        AccessCommand::CreateRole(draft(team.id, "  ")),
        ErrorCode::Invalid,
        why(roles::role_name("  ")),
    )?;
    w.me().refused(
        AccessCommand::CreateRole(RoleDraft {
            colour: Some(0x0100_0000),
            ..draft(team.id, "Editors")
        }),
        ErrorCode::Invalid,
        why(roles::colour(0x0100_0000)),
    )?;
    let role = made(
        w,
        RoleDraft {
            workspace: team.id,
            name: " Editors ".into(),
            colour: Some(0x0033_66FF),
            mentionable: true,
            hoist: true,
        },
    )?;
    same!(
        (
            role.workspace,
            role.name.as_str(),
            role.colour,
            role.position,
            role.is_base,
            role.hoist,
            role.mentionable,
            role.member_count
        ),
        (
            team.id,
            "Editors",
            Some(0x0033_66FF),
            1,
            false,
            true,
            true,
            0
        ),
        "made just above Member, held by nobody yet"
    );
    let all = roles_of(w, team.id)?;
    same!(
        ranks(&all),
        vec![
            ("Admin", 3),
            ("Moderator", 2),
            ("Editors", 1),
            ("Member", 0)
        ],
        "the others moved up"
    );
    same!(
        all.granted(Subject::Role(role.id)),
        Vec::<&str>::new(),
        "allowed nothing yet"
    );
    // A member who may not manage roles.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me().refused(
        AccessCommand::CreateRole(draft(theirs.id, "Mine")),
        ErrorCode::Forbidden,
        roles::NO_MANAGE_ROLES,
    )
}

fn update_role(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let role = made(w, draft(team.id, "Editors"))?;
    let change = RoleChange {
        name: Some("Writers".into()),
        colour: Some(Some(0x00AB_CDEF)),
        hoist: Some(true),
        ..RoleChange::of(role.id)
    };
    let got = w.me().access(AccessCommand::UpdateRole(change))?;
    let changed = want!(got, AccessReply::Role(r) => r);
    same!(
        (
            changed.id,
            changed.name.as_str(),
            changed.colour,
            changed.hoist,
            changed.mentionable,
            changed.position
        ),
        (role.id, "Writers", Some(0x00AB_CDEF), true, false, 1),
        "what was set changed, the rest kept"
    );
    let got = w.me().access(AccessCommand::UpdateRole(RoleChange {
        colour: Some(None),
        ..RoleChange::of(role.id)
    }))?;
    let plain = want!(got, AccessReply::Role(r) => r);
    same!(
        (plain.name.as_str(), plain.colour),
        ("Writers", None),
        "its colour taken away"
    );
    // The name is checked before the role is looked for.
    w.me().refused(
        AccessCommand::UpdateRole(RoleChange {
            name: Some(String::new()),
            ..RoleChange::of(unknown())
        }),
        ErrorCode::Invalid,
        why(roles::role_name("")),
    )?;
    w.me().refused(
        AccessCommand::UpdateRole(RoleChange::of(unknown())),
        ErrorCode::NotFound,
        roles::NO_SUCH_ROLE,
    )?;
    let member = role_named(&roles_of(w, team.id)?, "Member")?;
    w.me().refused(
        AccessCommand::UpdateRole(RoleChange {
            name: Some("Everyone".into()),
            ..RoleChange::of(member)
        }),
        ErrorCode::Invalid,
        roles::BASE_ROLE_FIXED,
    )?;
    // Someone else's Admin changes what is below them, not their own.
    let me = w.my_id();
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let their_roles = roles_of(w, theirs.id)?;
    let (admin, moderator) = (
        role_named(&their_roles, "Admin")?,
        role_named(&their_roles, "Moderator")?,
    );
    w.me().refused(
        AccessCommand::UpdateRole(RoleChange::of(moderator)),
        ErrorCode::Forbidden,
        roles::NO_MANAGE_ROLES,
    )?;
    w.make_admin(theirs.id, me)?;
    w.me().refused(
        AccessCommand::UpdateRole(RoleChange::of(admin)),
        ErrorCode::Forbidden,
        roles::ROLE_ABOVE,
    )?;
    let got = w.me().access(AccessCommand::UpdateRole(RoleChange {
        mentionable: Some(false),
        ..RoleChange::of(moderator)
    }))?;
    let below = want!(got, AccessReply::Role(r) => r);
    same!(
        (below.id, below.mentionable),
        (moderator, false),
        "a role below theirs"
    );
    Ok(())
}

fn reorder_roles(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let editors = made(w, draft(team.id, "Editors"))?.id;
    let all = roles_of(w, team.id)?;
    let (admin, moderator, member) = (
        role_named(&all, "Admin")?,
        role_named(&all, "Moderator")?,
        role_named(&all, "Member")?,
    );
    let reorder = |order: Vec<RoleId>| AccessCommand::ReorderRoles {
        workspace: team.id,
        order,
    };
    // Every role but Member, once each.
    for order in [
        vec![admin, moderator],
        vec![admin, moderator, editors, member],
        vec![admin, moderator, moderator],
    ] {
        w.me()
            .refused(reorder(order), ErrorCode::Invalid, roles::BAD_ORDER)?;
    }
    let got = w.me().access(reorder(vec![admin, editors, moderator]))?;
    let moved = want!(got, AccessReply::Roles(r) => r);
    same!(
        ranks(&moved),
        vec![
            ("Admin", 3),
            ("Editors", 2),
            ("Moderator", 1),
            ("Member", 0)
        ],
        "Editors above Moderators now"
    );
    // A role's place may change what everyone may do.
    permissions_changed(w, team.id)?;
    let kept = roles_of(w, team.id)?;
    same!(ranks(&kept), ranks(&moved), "kept in that order");
    // Someone else's Admin can't move their own role.
    let me = w.my_id();
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.make_admin(theirs.id, me)?;
    let their_roles = roles_of(w, theirs.id)?;
    let (admin, moderator) = (
        role_named(&their_roles, "Admin")?,
        role_named(&their_roles, "Moderator")?,
    );
    w.me().refused(
        AccessCommand::ReorderRoles {
            workspace: theirs.id,
            order: vec![moderator, admin],
        },
        ErrorCode::Forbidden,
        roles::ROLE_ABOVE,
    )
}

fn delete_role(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let editors = made(w, draft(team.id, "Editors"))?.id;
    let got = w.me().access(AccessCommand::DeleteRole { role: editors })?;
    let gone = want!(got, AccessReply::RoleDeleted(d) => d);
    same!(
        gone,
        RoleDeleted {
            workspace: team.id,
            role: editors
        },
        "deleted"
    );
    // With its grants and access: what everyone may do may change.
    permissions_changed(w, team.id)?;
    let all = roles_of(w, team.id)?;
    same!(
        all.roles
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Admin", "Moderator", "Member"],
        "gone from the list"
    );
    w.me().refused(
        AccessCommand::DeleteRole { role: editors },
        ErrorCode::NotFound,
        roles::NO_SUCH_ROLE,
    )?;
    w.me().refused(
        AccessCommand::DeleteRole {
            role: role_named(&all, "Member")?,
        },
        ErrorCode::Invalid,
        roles::BASE_ROLE_FIXED,
    )
}
