//! Access's commands about who holds roles and what roles and people may
//! do (C20): a member's roles, granting and revoking.

use kizuna_client_core::backend::{
    AccessCommand, AccessReply, ErrorCode, HeldRole, PersonId, RoleId, Subject, WorkspaceGrant,
    WorkspaceKind,
};
use kizuna_contract_access::roles;

use super::roles::{permissions_changed, role_named, roles_of};
use super::{create, joined_theirs, sorted, unknown, with_member};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "set_member_roles",
        covers: &[roles::SET_MEMBER_ROLES],
        run: set_member_roles,
    },
    Scenario {
        name: "grant",
        covers: &[roles::GRANT],
        run: grant,
    },
    Scenario {
        name: "revoke",
        covers: &[roles::REVOKE],
        run: revoke,
    },
];

/// `role`, held for good.
fn held(role: RoleId) -> HeldRole {
    HeldRole {
        role,
        until_ms: None,
    }
}

fn set_member_roles(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let all = roles_of(w, team.id)?;
    let (admin, moderator, member) = (
        role_named(&all, "Admin")?,
        role_named(&all, "Moderator")?,
        role_named(&all, "Member")?,
    );
    let set = |person: PersonId, roles: Vec<HeldRole>| AccessCommand::SetMemberRoles {
        workspace: team.id,
        person,
        roles,
    };
    // The list first: each role once, each end in the future.
    w.me().refused(
        set(them.id, vec![held(moderator), held(moderator)]),
        ErrorCode::Invalid,
        roles::BAD_HELD,
    )?;
    w.me().refused(
        set(
            them.id,
            vec![HeldRole {
                role: moderator,
                until_ms: Some(1),
            }],
        ),
        ErrorCode::Invalid,
        roles::BAD_UNTIL,
    )?;
    let stranger = w.stranger()?;
    w.me().refused(
        set(stranger.id, vec![held(moderator)]),
        ErrorCode::Invalid,
        roles::NOT_A_MEMBER_THERE,
    )?;
    w.me().refused(
        set(them.id, vec![held(member)]),
        ErrorCode::Invalid,
        roles::BASE_ROLE_FIXED,
    )?;
    w.me().refused(
        set(them.id, vec![held(unknown())]),
        ErrorCode::NotFound,
        roles::NO_SUCH_ROLE,
    )?;
    let got = w
        .me()
        .access(set(them.id, vec![held(moderator), held(admin)]))?;
    let given = want!(got, AccessReply::MemberRoles(m) => m);
    same!(
        (
            given.workspace,
            given.person,
            sorted(given.roles.iter().map(|h| (h.role, h.until_ms)).collect())
        ),
        (
            team.id,
            them.id,
            sorted(vec![(moderator, None), (admin, None)])
        ),
        "they hold both"
    );
    let counts = roles_of(w, team.id)?;
    same!(
        counts
            .roles
            .iter()
            .map(|r| r.member_count)
            .collect::<Vec<_>>(),
        vec![1, 1, 2],
        "held by them; Member by everyone"
    );
    let got = w.me().access(set(them.id, vec![held(moderator)]))?;
    let taken = want!(got, AccessReply::MemberRoles(m) => m);
    same!(
        taken.roles,
        vec![held(moderator)],
        "Admin taken, Moderator kept"
    );
    // The person's own roles: what they may do may change.
    let got = w.me().access(set(me, vec![held(moderator)]))?;
    let mine = want!(got, AccessReply::MemberRoles(m) => m);
    same!(
        (mine.person, mine.roles),
        (me, vec![held(moderator)]),
        "their own"
    );
    permissions_changed(w, team.id)?;
    // Someone else's Admin can't change the owner's.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.make_admin(theirs.id, me)?;
    w.me().refused(
        AccessCommand::SetMemberRoles {
            workspace: theirs.id,
            person: theirs.owner_id,
            roles: Vec::new(),
        },
        ErrorCode::Forbidden,
        roles::PERSON_ABOVE,
    )
}

fn grant(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (team, them) = with_member(w, WorkspaceKind::Team)?;
    let moderator = role_named(&roles_of(w, team.id)?, "Moderator")?;
    let to_moderators = WorkspaceGrant {
        workspace: team.id,
        capability: "manage_channels".into(),
        to: Subject::Role(moderator),
        until_ms: None,
    };
    // The contract's rules first: a capability it knows, an end ahead.
    w.me().refused(
        AccessCommand::Grant(WorkspaceGrant {
            capability: "fly".into(),
            ..to_moderators.clone()
        }),
        ErrorCode::Invalid,
        roles::UNKNOWN_CAPABILITY,
    )?;
    w.me().refused(
        AccessCommand::Grant(WorkspaceGrant {
            until_ms: Some(1),
            ..to_moderators.clone()
        }),
        ErrorCode::Invalid,
        roles::BAD_UNTIL,
    )?;
    let stranger = w.stranger()?;
    w.me().refused(
        AccessCommand::Grant(WorkspaceGrant {
            to: Subject::Person(stranger.id),
            ..to_moderators.clone()
        }),
        ErrorCode::Invalid,
        roles::NOT_A_MEMBER_THERE,
    )?;
    w.me().refused(
        AccessCommand::Grant(WorkspaceGrant {
            to: Subject::Role(unknown()),
            ..to_moderators.clone()
        }),
        ErrorCode::NotFound,
        roles::NO_SUCH_ROLE,
    )?;
    let got = w.me().access(AccessCommand::Grant(to_moderators.clone()))?;
    same!(
        want!(got, AccessReply::Granted(g) => g),
        to_moderators,
        "Moderators may manage channels"
    );
    // A role's grant may change what everyone may do.
    permissions_changed(w, team.id)?;
    let to_them = WorkspaceGrant {
        workspace: team.id,
        capability: "kick_members".into(),
        to: Subject::Person(them.id),
        until_ms: None,
    };
    let got = w.me().access(AccessCommand::Grant(to_them.clone()))?;
    same!(
        want!(got, AccessReply::Granted(g) => g),
        to_them,
        "they may kick, by name"
    );
    let all = roles_of(w, team.id)?;
    same!(
        (
            all.granted(Subject::Role(moderator))
                .contains(&"manage_channels"),
            all.granted(Subject::Person(them.id))
        ),
        (true, vec!["kick_members"]),
        "both kept"
    );
    // Someone else's Admin can't grant to their own role.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    let admin = role_named(&roles_of(w, theirs.id)?, "Admin")?;
    let to_admins = WorkspaceGrant {
        workspace: theirs.id,
        capability: "pin_messages".into(),
        to: Subject::Role(admin),
        until_ms: None,
    };
    w.me().refused(
        AccessCommand::Grant(to_admins.clone()),
        ErrorCode::Forbidden,
        roles::NO_MANAGE_ROLES,
    )?;
    w.make_admin(theirs.id, me)?;
    w.me().refused(
        AccessCommand::Grant(to_admins),
        ErrorCode::Forbidden,
        roles::ROLE_ABOVE,
    )
}

fn revoke(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let member = role_named(&roles_of(w, team.id)?, "Member")?;
    let unpin = || AccessCommand::Revoke {
        workspace: team.id,
        capability: "pin_messages".into(),
        from: Subject::Role(member),
    };
    let got = w.me().access(unpin())?;
    let revoked = want!(got, AccessReply::Revoked(g) => g);
    same!(
        revoked,
        WorkspaceGrant {
            workspace: team.id,
            capability: "pin_messages".into(),
            to: Subject::Role(member),
            until_ms: None,
        },
        "members no longer pin"
    );
    permissions_changed(w, team.id)?;
    let kept = roles_of(w, team.id)?;
    same!(
        kept.granted(Subject::Role(member)),
        vec!["create_channels", "mention_everyone", "manage_invites"],
        "the rest kept"
    );
    // Not granted: the same answer, nothing changes.
    let got = w.me().access(unpin())?;
    same!(
        want!(got, AccessReply::Revoked(g) => g),
        revoked,
        "taken already"
    );
    w.me().refused(
        AccessCommand::Revoke {
            workspace: team.id,
            capability: "fly".into(),
            from: Subject::Role(member),
        },
        ErrorCode::Invalid,
        roles::UNKNOWN_CAPABILITY,
    )?;
    // Someone else's Admin can't take from the owner.
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.make_admin(theirs.id, me)?;
    w.me().refused(
        AccessCommand::Revoke {
            workspace: theirs.id,
            capability: "manage_invites".into(),
            from: Subject::Person(theirs.owner_id),
        },
        ErrorCode::Forbidden,
        roles::PERSON_ABOVE,
    )
}
