//! Members (slices 7.4, 4.3), leaving and kicking (4.5), and personal
//! invites (4.7) in and out of the wire.

use kizuna_client_core::backend::{
    Departure, DirectoryCommand, DirectoryReply, InvitesSent, Member, MemberGroup, MemberLeft,
    MemberPage, MemberQuery, PersonalInvite, WorkspaceKind,
};
use kizuna_contract_directory as directory;
use kizuna_contract_envelope::Message as _;

use super::*;

const SPACE: [u8; 16] = [7; 16];
const ADA: [u8; 16] = [9; 16];
const MEI: [u8; 16] = [8; 16];
const ADMIN: [u8; 16] = [5; 16];

#[test]
fn the_member_list_round_trips() {
    let query = MemberQuery {
        query: "me".into(),
        offset: 20,
        limit: 10,
        people: vec![id(&MEI)],
        by_group: true,
        ..MemberQuery::everyone(id(&SPACE))
    };
    let fetch = Command::Directory(DirectoryCommand::FetchMembers(query));
    let asked: directory::FetchMembers = sent(&fetch, directory::FETCH_MEMBERS);
    assert_eq!(
        asked,
        directory::FetchMembers {
            workspace_id: SPACE.to_vec(),
            query: "me".into(),
            offset: 20,
            limit: 10,
            principal_ids: vec![MEI.to_vec()],
            by_group: true,
        }
    );

    let page = directory::Members {
        members: vec![directory::Member {
            principal_id: MEI.to_vec(),
            username: "mei".into(),
            display_name: "Mei".into(),
            nickname: "M".into(),
            joined_at_ms: 10,
            role_ids: vec![ADMIN.to_vec()],
            group_role_id: ADMIN.to_vec(),
            timed_out_until_ms: 0,
            awaiting_rules: true,
            rules_agreed_at_ms: 0,
        }],
        total: 31,
        groups: vec![
            directory::MemberGroup {
                role_id: ADMIN.to_vec(),
                total: 1,
            },
            directory::MemberGroup {
                role_id: Vec::new(),
                total: 30,
            },
        ],
    };
    assert_eq!(
        result(&fetch, yes(directory::MEMBERS_TYPE, &page)),
        Ok(Reply::Directory(DirectoryReply::Members(MemberPage {
            members: vec![Member {
                person: id(&MEI),
                username: "mei".into(),
                display_name: "Mei".into(),
                nickname: "M".into(),
                joined_at_ms: 10,
                roles: vec![id(&ADMIN)],
                group: Some(id(&ADMIN)),
                timed_out_until_ms: None,
                awaiting_rules: true,
                rules_agreed_at_ms: None,
            }],
            total: 31,
            groups: vec![
                MemberGroup {
                    role: Some(id(&ADMIN)),
                    total: 1
                },
                MemberGroup {
                    role: None,
                    total: 30
                },
            ],
        })))
    );
    let broken = directory::Members {
        members: vec![directory::Member {
            role_ids: vec![vec![3]],
            ..page.members.first().cloned().unwrap_or_default()
        }],
        ..page
    };
    assert_eq!(
        result(&fetch, yes(directory::MEMBERS_TYPE, &broken)),
        Err(BackendError::NotUnderstood),
        "a bad role id"
    );
}

#[test]
fn leaving_and_kicking_round_trip() {
    let leave = Command::Directory(DirectoryCommand::LeaveWorkspace {
        workspace: id(&SPACE),
    });
    let asked: directory::LeaveWorkspace = sent(&leave, directory::LEAVE_WORKSPACE);
    assert_eq!(asked.workspace_id, SPACE.to_vec());
    let left = directory::MemberLeft {
        workspace_id: SPACE.to_vec(),
        principal_id: ADA.to_vec(),
        departure: Departure::Left.into(),
        reason: String::new(),
        member_count: 11,
    };
    let want = MemberLeft {
        workspace: id(&SPACE),
        person: id(&ADA),
        departure: Departure::Left,
        reason: String::new(),
        member_count: 11,
    };
    assert_eq!(
        result(&leave, yes(directory::MEMBER_LEFT_TYPE, &left)),
        Ok(Reply::Directory(DirectoryReply::Left(want.clone())))
    );
    let refused = Some(reply::Result::Error(kizuna_contract_envelope::Error {
        code: ErrorCode::Forbidden.into(),
        message: directory::OWNER_STAYS.into(),
        ..kizuna_contract_envelope::Error::default()
    }));
    assert_eq!(result(&leave, refused), forbidden(directory::OWNER_STAYS));

    let kick = Command::Directory(DirectoryCommand::KickMember {
        workspace: id(&SPACE),
        person: id(&MEI),
        reason: "Spam".into(),
    });
    let asked: directory::KickMember = sent(&kick, directory::KICK_MEMBER);
    assert_eq!(
        (
            asked.workspace_id,
            asked.principal_id,
            asked.reason.as_str()
        ),
        (SPACE.to_vec(), MEI.to_vec(), "Spam")
    );
    let kicked = directory::MemberLeft {
        principal_id: MEI.to_vec(),
        departure: Departure::Kicked.into(),
        reason: "Spam".into(),
        // Gone already: the server counts nothing (and never below 0).
        member_count: -1,
        ..left.clone()
    };
    let Ok(Reply::Directory(DirectoryReply::Left(k))) =
        result(&kick, yes(directory::MEMBER_LEFT_TYPE, &kicked))
    else {
        panic!("a departure")
    };
    assert_eq!(
        (k.departure, k.reason.as_str(), k.member_count),
        (Departure::Kicked, "Spam", 0)
    );

    // Pushed to every session of the person who went.
    assert_eq!(
        pushed(directory::MEMBER_LEFT, &left.encode_to_vec()),
        Some(Push::MemberLeft(want))
    );
    assert_eq!(pushed(directory::MEMBER_LEFT, b"\xff"), None);
}

#[test]
fn personal_invites_round_trip() {
    let invite = Command::Directory(DirectoryCommand::InviteMembers {
        workspace: id(&SPACE),
        people: vec![id(&ADA), id(&MEI)],
    });
    let asked: directory::InviteMembers = sent(&invite, directory::INVITE_MEMBERS);
    assert_eq!(
        (asked.workspace_id, asked.principal_ids),
        (SPACE.to_vec(), vec![ADA.to_vec(), MEI.to_vec()])
    );
    let outcome = directory::InvitesSent {
        invited: vec![ADA.to_vec()],
        members: vec![MEI.to_vec()],
        invited_before: Vec::new(),
        not_invited: vec![ADMIN.to_vec()],
    };
    assert_eq!(
        result(&invite, yes(directory::INVITES_SENT_TYPE, &outcome)),
        Ok(Reply::Directory(DirectoryReply::InvitesSent(InvitesSent {
            invited: vec![id(&ADA)],
            members: vec![id(&MEI)],
            invited_before: Vec::new(),
            not_invited: vec![id(&ADMIN)],
        })))
    );

    let to_me = directory::PersonalInvite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: SPACE.to_vec(),
        workspace_name: "Garden".into(),
        kind: directory::Kind::Team.into(),
        member_count: 5,
        icon_colour: Some(1),
        invited_by: ADMIN.to_vec(),
        invited_by_name: "Sam".into(),
        created_at_ms: 70,
        expires_at_ms: 0,
    };
    let want = PersonalInvite {
        code: "8XK2PQ7M4D9R".into(),
        workspace: id(&SPACE),
        workspace_name: "Garden".into(),
        kind: WorkspaceKind::Team,
        member_count: 5,
        icon_colour: Some(1),
        invited_by: id(&ADMIN),
        invited_by_name: "Sam".into(),
        created_at_ms: 70,
        expires_at_ms: None,
    };
    let mine = directory::MyInvites {
        invites: vec![to_me.clone()],
    };
    let fetch = Command::Directory(DirectoryCommand::FetchMyInvites);
    let _: directory::FetchMyInvites = sent(&fetch, directory::FETCH_MY_INVITES);
    assert_eq!(
        result(&fetch, yes(directory::MY_INVITES_TYPE, &mine)),
        Ok(Reply::Directory(DirectoryReply::MyInvites(vec![
            want.clone()
        ])))
    );
    // Declining answers with what's left.
    let decline = Command::Directory(DirectoryCommand::DeclineInvite {
        code: want.code.clone(),
    });
    let asked: directory::DeclineInvite = sent(&decline, directory::DECLINE_INVITE);
    assert_eq!(asked.code, want.code);
    assert_eq!(
        result(
            &decline,
            yes(directory::MY_INVITES_TYPE, &directory::MyInvites::default())
        ),
        Ok(Reply::Directory(DirectoryReply::MyInvites(Vec::new())))
    );

    // Pushed to every session of the invitee.
    assert_eq!(
        pushed(directory::INVITE_RECEIVED, &to_me.encode_to_vec()),
        Some(Push::InviteReceived(want))
    );
    let no_inviter = directory::PersonalInvite {
        invited_by: Vec::new(),
        ..to_me
    };
    assert_eq!(
        pushed(directory::INVITE_RECEIVED, &no_inviter.encode_to_vec()),
        None,
        "a bad id: skipped"
    );
}
