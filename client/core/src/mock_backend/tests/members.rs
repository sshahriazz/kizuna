//! Changing a workspace, the rail's order, members, leaving and kicking,
//! and personal invites (C19).

use kizuna_contract_directory as directory;

use super::*;
use crate::backend::{
    Departure, IdentityCommand, IdentityReply, Invite, MemberQuery, PersonId, PersonalInvite, Push,
    WorkspaceCategory, WorkspaceChange, WorkspaceVisibility,
};
use crate::mock::{ME_ID, person_id};

fn directory(result: Result<Reply, BackendError>) -> DirectoryReply {
    match result {
        Ok(Reply::Directory(reply)) => reply,
        other => panic!("a directory answer, got {other:?}"),
    }
}

/// A new workspace of the mock person's.
fn made(b: &mut MockBackend, kind: WorkspaceKind) -> Workspace {
    let DirectoryReply::WorkspaceCreated(w) = directory(ask(
        b,
        DirectoryCommand::CreateWorkspace {
            name: "Book club".into(),
            kind,
        },
        Moment::ZERO,
    )) else {
        panic!("made")
    };
    w
}

/// Someone else's workspace of five, joined with an invite.
fn joined(b: &mut MockBackend, like: &Workspace) -> Workspace {
    let theirs = Workspace {
        id: foreign_id(1),
        name: "Garden".into(),
        owner_id: person_id("mei"),
        member_count: 4,
        ..like.clone()
    };
    b.add_invite_to(
        theirs.clone(),
        Invite {
            code: "8XK2PQ7M4D9R".into(),
            workspace_id: theirs.id,
            created_by: theirs.owner_id,
            created_by_name: "Mei Chen".into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: 0,
            revoked: false,
        },
    );
    let DirectoryReply::Joined(w) = directory(ask(
        b,
        DirectoryCommand::AcceptInvite {
            code: "8XK2PQ7M4D9R".into(),
        },
        Moment::ZERO,
    )) else {
        panic!("joined")
    };
    w
}

#[test]
fn workspaces_change_and_reorder_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let club = made(&mut b, WorkspaceKind::Community);
    let team = made(&mut b, WorkspaceKind::Team);
    let mut change = WorkspaceChange::of(club.id);
    change.description = Some("We read.".into());
    change.visibility = Some(WorkspaceVisibility::Public);
    change.category = Some(WorkspaceCategory::Education);
    change.icon_colour = Some(Some(2));
    let DirectoryReply::WorkspaceUpdated(now) =
        directory(ask(&mut b, DirectoryCommand::UpdateWorkspace(change), t))
    else {
        panic!("updated")
    };
    assert_eq!(now.visibility, WorkspaceVisibility::Public);
    assert_eq!(
        (now.about.description.as_str(), now.about.icon_colour),
        ("We read.", Some(2))
    );
    // A team stays private; someone else's isn't the person's to change.
    let mut public_team = WorkspaceChange::of(team.id);
    public_team.visibility = Some(WorkspaceVisibility::Public);
    assert_eq!(
        ask(&mut b, DirectoryCommand::UpdateWorkspace(public_team), t),
        refused(ErrorCode::Invalid, directory::discover::TEAMS_ARE_PRIVATE)
    );
    let garden = joined(&mut b, &club);
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::UpdateWorkspace(WorkspaceChange::of(garden.id)),
            t
        ),
        refused(ErrorCode::Forbidden, directory::NO_MANAGE)
    );

    // Handing over: to a member, never to oneself.
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::TransferOwnership {
                workspace: team.id,
                to: ME_ID
            },
            t
        ),
        refused(ErrorCode::Invalid, directory::TRANSFER_TO_YOURSELF)
    );

    // The rail: as named, then the rest; a workspace named twice refused.
    assert_eq!(
        directory(ask(
            &mut b,
            DirectoryCommand::ReorderWorkspaces {
                order: vec![garden.id, team.id]
            },
            t
        )),
        DirectoryReply::WorkspaceOrder(vec![garden.id, team.id, club.id])
    );
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::ReorderWorkspaces {
                order: vec![club.id, club.id]
            },
            t
        ),
        refused(ErrorCode::Invalid, directory::NAMED_TWICE)
    );
}

#[test]
fn members_leave_and_are_kicked_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let club = made(&mut b, WorkspaceKind::Community);
    let garden = joined(&mut b, &club);
    assert_eq!(garden.member_count, 5);

    // Everyone, and by name, a page at a time.
    let DirectoryReply::Members(page) = directory(ask(
        &mut b,
        DirectoryCommand::FetchMembers(MemberQuery::everyone(garden.id)),
        t,
    )) else {
        panic!("members")
    };
    assert_eq!((page.total, page.members.len()), (5, 5));
    assert!(page.members.iter().any(|m| m.person == ME_ID));
    let DirectoryReply::Members(page) = directory(ask(
        &mut b,
        DirectoryCommand::FetchMembers(MemberQuery {
            query: "mei".into(),
            by_group: true,
            ..MemberQuery::everyone(garden.id)
        }),
        t,
    )) else {
        panic!("members")
    };
    assert_eq!(page.total, 1);
    assert_eq!(page.groups.first().map(|g| g.total), Some(1));
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::FetchMembers(MemberQuery::everyone(foreign_id(7))),
            t
        ),
        refused(ErrorCode::Forbidden, directory::NOT_A_MEMBER)
    );

    // Kicking: an admin's (the owner's, in the mock), never oneself.
    let kick = |workspace, person| DirectoryCommand::KickMember {
        workspace,
        person,
        reason: "Spam ".into(),
    };
    assert_eq!(
        ask(&mut b, kick(garden.id, person_id("mei")), t),
        refused(ErrorCode::Forbidden, directory::NO_KICK)
    );
    assert_eq!(
        ask(&mut b, kick(club.id, ME_ID), t),
        refused(ErrorCode::Invalid, directory::KICK_YOURSELF)
    );
    let DirectoryReply::Left(gone) = directory(ask(&mut b, kick(club.id, person_id("mei")), t))
    else {
        panic!("kicked")
    };
    assert_eq!(
        (gone.departure, gone.reason.as_str(), gone.member_count),
        (Departure::Kicked, "", 0),
        "not a member: nothing changed, nothing counted (as the server)"
    );

    // Leaving: not the owner; the workspace goes from the list.
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::LeaveWorkspace { workspace: club.id },
            t
        ),
        refused(ErrorCode::Forbidden, directory::OWNER_STAYS)
    );
    let DirectoryReply::Left(left) = directory(ask(
        &mut b,
        DirectoryCommand::LeaveWorkspace {
            workspace: garden.id,
        },
        t,
    )) else {
        panic!("left")
    };
    assert_eq!(
        (left.person, left.departure, left.member_count),
        (ME_ID, Departure::Left, 4)
    );
    let DirectoryReply::MyWorkspaces { workspaces, .. } =
        directory(ask(&mut b, DirectoryCommand::FetchMyWorkspaces, t))
    else {
        panic!("mine")
    };
    assert_eq!(
        workspaces.iter().map(|w| w.id).collect::<Vec<_>>(),
        [club.id]
    );
}

#[test]
fn personal_invites_work_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let club = made(&mut b, WorkspaceKind::Community);
    let (mei, nobody) = (person_id("mei"), foreign_id(8));
    let invite = |people: Vec<_>| DirectoryCommand::InviteMembers {
        workspace: club.id,
        people,
    };
    let DirectoryReply::InvitesSent(sent) =
        directory(ask(&mut b, invite(vec![mei, ME_ID, nobody, mei]), t))
    else {
        panic!("sent")
    };
    assert_eq!(
        (sent.invited, sent.members, sent.not_invited),
        (vec![mei], vec![ME_ID], vec![nobody])
    );
    let DirectoryReply::InvitesSent(again) = directory(ask(&mut b, invite(vec![mei]), t)) else {
        panic!("sent")
    };
    assert_eq!(again.invited_before, [mei]);
    assert_eq!(
        ask(&mut b, invite(Vec::new()), t),
        refused(ErrorCode::Invalid, directory::BAD_INVITEES)
    );
    // Finding people for the dialog says who holds one.
    let Ok(Reply::Identity(IdentityReply::People(found))) = ask(
        &mut b,
        IdentityCommand::SearchPeople {
            query: "mei".into(),
            workspace: Some(club.id),
            limit: 0,
        },
        t,
    ) else {
        panic!("people")
    };
    assert!(
        found
            .iter()
            .any(|f| f.profile.id == mei && f.invited && !f.member)
    );

    // Invites to the mock person: pushed, listed, declined.
    let to_me = PersonalInvite {
        code: "3RTYPQ7M4D9R".into(),
        workspace: foreign_id(4),
        workspace_name: "Garden".into(),
        kind: WorkspaceKind::Team,
        member_count: 3,
        icon_colour: None,
        invited_by: mei,
        invited_by_name: "Mei Chen".into(),
        created_at_ms: 0,
        expires_at_ms: None,
    };
    b.invite_me(to_me.clone());
    let (_, events) = exchange(&mut b, DirectoryCommand::FetchMyInvites.into());
    assert!(events.contains(&Event::Pushed(Push::InviteReceived(to_me.clone()))));
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Reply(_, Ok(Reply::Directory(DirectoryReply::MyInvites(list)))) if *list == [to_me.clone()]
    )));
    assert_eq!(
        directory(ask(
            &mut b,
            DirectoryCommand::DeclineInvite {
                code: "3rty-pq7m-4d9r".into()
            },
            t
        )),
        DirectoryReply::MyInvites(Vec::new())
    );
}

/// Transfer ownership's finder: only those who hold the capability asked
/// for, the owner first among them, paged and searched as everyone is;
/// an unknown capability is refused as the server refuses it.
#[test]
fn members_holding_a_capability_are_listed_like_the_server_s() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let club = made(&mut b, WorkspaceKind::Community);
    let garden = joined(&mut b, &club);
    let members = |b: &mut MockBackend, query: MemberQuery| {
        let DirectoryReply::Members(page) =
            directory(ask(b, DirectoryCommand::FetchMembers(query), t))
        else {
            panic!("members")
        };
        page
    };
    // A plain member may not ask (it would name who is timed out).
    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::FetchMembers(MemberQuery::holding(garden.id, "manage_invites")),
            t
        ),
        refused(ErrorCode::Forbidden, directory::NO_CAPABILITY_FILTER)
    );
    // Someone who may time members out may.
    b.make_moderator(garden.id, ME_ID);
    let managers = members(&mut b, MemberQuery::holding(garden.id, "manage_workspace"));
    let people: Vec<PersonId> = managers.members.iter().map(|m| m.person).collect();
    assert_eq!(
        (managers.total, people),
        (1, vec![person_id("mei")]),
        "the owner"
    );

    // One made an Admin holds it too; a search narrows them.
    let everyone = members(&mut b, MemberQuery::everyone(garden.id));
    let other = everyone
        .members
        .iter()
        .find(|m| m.person != ME_ID && m.person != person_id("mei"))
        .expect("another member")
        .clone();
    b.make_admin(garden.id, other.person);
    let managers = members(&mut b, MemberQuery::holding(garden.id, "manage_workspace"));
    assert_eq!(managers.total, 2);
    assert!(managers.members.iter().any(|m| m.person == other.person));
    let found = members(
        &mut b,
        MemberQuery {
            query: other.username.clone(),
            ..MemberQuery::holding(garden.id, "manage_workspace")
        },
    );
    assert_eq!(found.total, 1);
    let page = members(
        &mut b,
        MemberQuery {
            limit: 1,
            offset: 1,
            ..MemberQuery::holding(garden.id, "manage_workspace")
        },
    );
    assert_eq!((page.total, page.members.len()), (2, 1));

    assert_eq!(
        ask(
            &mut b,
            DirectoryCommand::FetchMembers(MemberQuery::holding(garden.id, "rule_everything")),
            t
        ),
        refused(ErrorCode::Invalid, directory::UNKNOWN_CAPABILITY)
    );
}
