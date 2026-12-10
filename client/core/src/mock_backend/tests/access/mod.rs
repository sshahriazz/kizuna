//! Roles, channel access, moderation, permissions and screening (C20), as
//! the server answers them: roles and grants here, the rest in `sanctions`.

use kizuna_contract_access::{self as contract, roles};

use super::*;
use crate::backend::{
    AccessCommand, AccessPush, AccessReply, HeldRole, Push, RoleChange, RoleDraft, Subject,
    WorkspaceGrant,
};
use crate::mock::{ME_ID, person_id};

mod sanctions;

fn access(b: &mut MockBackend, command: AccessCommand) -> Result<AccessReply, BackendError> {
    match ask(b, command, Moment::ZERO) {
        Ok(Reply::Access(reply)) => Ok(reply),
        Ok(other) => panic!("an access answer, got {other:?}"),
        Err(e) => Err(e),
    }
}

fn no(code: ErrorCode, why: &str) -> Result<AccessReply, BackendError> {
    Err(BackendError::Api(ApiError::new(code, why)))
}

/// Whether `access.permissions_changed` for `workspace` comes with the
/// answer to `command`.
fn told(b: &mut MockBackend, command: AccessCommand, workspace: WorkspaceId) -> bool {
    let (_, events) = exchange(b, command.into());
    events.contains(&Event::Pushed(Push::Access(
        AccessPush::PermissionsChanged { workspace },
    )))
}

/// A workspace of the mock person's with `others` more members (the mock
/// people after them, in order).
fn mine(b: &mut MockBackend, kind: WorkspaceKind, others: u32) -> Workspace {
    let mut w = make(b, "Garden", kind);
    if let Some(kept) = b.workspaces.iter_mut().find(|k| k.id == w.id) {
        kept.member_count += others;
        w = kept.clone();
    }
    w
}

fn roles_of(b: &mut MockBackend, workspace: WorkspaceId) -> crate::backend::Roles {
    let Ok(AccessReply::Roles(roles)) = access(b, AccessCommand::FetchRoles { workspace }) else {
        panic!("the roles")
    };
    roles
}

#[test]
fn a_workspace_starts_with_the_server_s_roles_and_the_owner_above_them() {
    let mut b = MockBackend::connected();
    let w = mine(&mut b, WorkspaceKind::Team, 2);
    let r = roles_of(&mut b, w.id);
    let shape: Vec<(&str, i32, bool, u32)> = r
        .roles
        .iter()
        .map(|r| (r.name.as_str(), r.position, r.is_base, r.member_count))
        .collect();
    assert_eq!(
        shape,
        [
            ("Admin", 2, false, 0),
            ("Moderator", 1, false, 0),
            ("Member", 0, true, 3)
        ]
    );
    assert_eq!(r.my_position, roles::OWNER_POSITION);
    let base = r.base().expect("a base role").id;
    assert_eq!(
        r.granted(Subject::Role(base)),
        [
            "create_channels",
            "pin_messages",
            "mention_everyone",
            "manage_invites"
        ]
    );
    assert_eq!(
        access(
            &mut b,
            AccessCommand::FetchRoles {
                workspace: foreign_id(9)
            }
        ),
        no(ErrorCode::Forbidden, contract::NOT_A_MEMBER)
    );
}

#[test]
fn roles_are_made_changed_reordered_and_deleted_as_the_server_says() {
    let mut b = MockBackend::connected();
    let w = mine(&mut b, WorkspaceKind::Community, 0);
    let draft = |name: &str| RoleDraft {
        workspace: w.id,
        name: name.into(),
        colour: Some(0x0011_2233),
        mentionable: true,
        hoist: false,
    };
    assert_eq!(
        access(&mut b, AccessCommand::CreateRole(draft(" "))),
        no(ErrorCode::Invalid, roles::BAD_ROLE_NAME)
    );
    let Ok(AccessReply::Role(editors)) =
        access(&mut b, AccessCommand::CreateRole(draft("Editors")))
    else {
        panic!("made")
    };
    assert_eq!((editors.position, editors.member_count), (1, 0));
    let r = roles_of(&mut b, w.id);
    let names: Vec<&str> = r.roles.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Admin", "Moderator", "Editors", "Member"]);

    let mut change = RoleChange::of(editors.id);
    change.colour = Some(None);
    let Ok(AccessReply::Role(changed)) = access(&mut b, AccessCommand::UpdateRole(change)) else {
        panic!("changed")
    };
    assert_eq!(changed.colour, None);
    let base = r.base().expect("a base role").id;
    assert_eq!(
        access(&mut b, AccessCommand::UpdateRole(RoleChange::of(base))),
        no(ErrorCode::Invalid, roles::BASE_ROLE_FIXED)
    );

    // Moving one may change what everyone may do.
    let order: Vec<_> = [0, 2, 1]
        .iter()
        .map(|i| r.roles.get(*i).expect("a role").id)
        .collect();
    assert!(told(
        &mut b,
        AccessCommand::ReorderRoles {
            workspace: w.id,
            order: order.clone()
        },
        w.id
    ));
    assert!(!told(
        &mut b,
        AccessCommand::ReorderRoles {
            workspace: w.id,
            order: order.clone()
        },
        w.id
    ));
    assert_eq!(
        access(
            &mut b,
            AccessCommand::ReorderRoles {
                workspace: w.id,
                order: order.get(..2).expect("two").to_vec()
            }
        ),
        no(ErrorCode::Invalid, roles::BAD_ORDER)
    );
    assert!(told(
        &mut b,
        AccessCommand::DeleteRole { role: editors.id },
        w.id
    ));
    assert_eq!(
        access(&mut b, AccessCommand::DeleteRole { role: editors.id }),
        no(ErrorCode::NotFound, roles::NO_SUCH_ROLE)
    );
}

#[test]
fn grants_and_held_roles_are_checked_whom_and_what() {
    let mut b = MockBackend::connected();
    let w = mine(&mut b, WorkspaceKind::Team, 1);
    let mei = person_id("mei");
    let r = roles_of(&mut b, w.id);
    let base = r.base().expect("a base role").id;
    let moderator = r.roles.get(1).expect("Moderator").id;
    let grant = |to, capability: &str, until_ms| WorkspaceGrant {
        workspace: w.id,
        capability: capability.into(),
        to,
        until_ms,
    };
    assert!(told(
        &mut b,
        AccessCommand::Grant(grant(Subject::Role(base), "kick_members", None)),
        w.id
    ));
    let refusals = [
        (
            grant(Subject::Role(base), "fly", None),
            ErrorCode::Invalid,
            roles::UNKNOWN_CAPABILITY,
        ),
        (
            grant(Subject::Role(base), "kick_members", Some(1)),
            ErrorCode::Invalid,
            roles::BAD_UNTIL,
        ),
        (
            grant(Subject::Person(ME_ID), "kick_members", None),
            ErrorCode::Forbidden,
            roles::PERSON_ABOVE,
        ),
        (
            grant(Subject::Person(person_id("lena")), "kick_members", None),
            ErrorCode::Invalid,
            roles::NOT_A_MEMBER_THERE,
        ),
        (
            grant(Subject::Role(foreign_id(3)), "kick_members", None),
            ErrorCode::NotFound,
            roles::NO_SUCH_ROLE,
        ),
    ];
    for (asked, code, why) in refusals {
        assert_eq!(access(&mut b, AccessCommand::Grant(asked)), no(code, why));
    }
    // Someone else's grant is theirs to hear.
    assert!(!told(
        &mut b,
        AccessCommand::Grant(grant(Subject::Person(mei), "view_audit_log", None)),
        w.id
    ));

    let held = |role| HeldRole {
        role,
        until_ms: None,
    };
    let set = |roles: Vec<HeldRole>| AccessCommand::SetMemberRoles {
        workspace: w.id,
        person: mei,
        roles,
    };
    let Ok(AccessReply::MemberRoles(now)) = access(&mut b, set(vec![held(moderator)])) else {
        panic!("held")
    };
    assert_eq!(now.roles, [held(moderator)]);
    assert_eq!(
        roles_of(&mut b, w.id).roles.get(1).map(|r| r.member_count),
        Some(1)
    );
    assert_eq!(
        access(&mut b, set(vec![held(base)])),
        no(ErrorCode::Invalid, roles::BASE_ROLE_FIXED)
    );
    assert_eq!(
        access(&mut b, set(vec![held(moderator), held(moderator)])),
        no(ErrorCode::Invalid, roles::BAD_HELD)
    );
}
