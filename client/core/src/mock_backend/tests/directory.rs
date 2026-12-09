//! Workspaces, invites and sessions.

use crate::time::Moment;

use super::*;
use crate::backend::{Invite, WorkspaceKind};

#[test]
fn invites_work_like_the_server_s() {
    use crate::backend::invites::display_code;
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let answer = |b: &mut MockBackend, command: Command| {
        let id = b.send(command, t);
        match answered(b.poll(t + BASE_RTT)).pop() {
            Some(Event::Reply(got, result)) if got == id => result,
            other => panic!("an answer, got {other:?}"),
        }
    };
    let Ok(Reply::WorkspaceCreated(mine)) = answer(
        &mut b,
        Command::CreateWorkspace {
            name: "Book club".into(),
            kind: WorkspaceKind::Community,
        },
    ) else {
        panic!("made")
    };
    // Only the offered choices.
    assert!(
        answer(
            &mut b,
            Command::CreateInvite {
                workspace: mine.id.clone(),
                expires_in_s: 5,
                max_uses: 0
            }
        )
        .is_err()
    );
    let Ok(Reply::Invite(made)) = answer(
        &mut b,
        Command::CreateInvite {
            workspace: mine.id.clone(),
            expires_in_s: 3_600,
            max_uses: 1,
        },
    ) else {
        panic!("an invite")
    };
    assert_eq!(made.uses_label(), "0 / 1");
    let Ok(Reply::Invites(list)) = answer(
        &mut b,
        Command::FetchInvites {
            workspace: mine.id.clone(),
        },
    ) else {
        panic!("the list")
    };
    assert_eq!(list, vec![made.clone()]);

    // Someone else's workspace: joined once; again is fine; used up.
    let theirs = Workspace {
        id: foreign_id(1),
        name: "Garden".into(),
        member_count: 4,
        ..mine.clone()
    };
    assert_ne!(theirs.id, mine.id);
    b.add_invite_to(
        theirs.clone(),
        Invite {
            code: "8XK2PQ7M4D9R".into(),
            workspace_id: theirs.id.clone(),
            max_uses: Some(1),
            ..made.clone()
        },
    );
    let Ok(Reply::Joined(joined)) = answer(
        &mut b,
        Command::AcceptInvite {
            code: "https://x.example/invite/8xk2-pq7m-4d9r".into(),
        },
    ) else {
        panic!("joined")
    };
    assert_eq!((joined.name.as_str(), joined.member_count), ("Garden", 5));
    assert!(matches!(
        answer(
            &mut b,
            Command::AcceptInvite {
                code: display_code("8XK2PQ7M4D9R")
            }
        ),
        Ok(Reply::Joined(_))
    ));
    let Ok(Reply::Invite(revoked)) = answer(
        &mut b,
        Command::RevokeInvite {
            workspace: mine.id.clone(),
            code: made.code.clone(),
        },
    ) else {
        panic!("revoked")
    };
    assert!(revoked.revoked);
    // Someone else's revoked invite says why, and who to ask.
    let elsewhere = Workspace {
        id: foreign_id(2),
        ..theirs
    };
    assert_ne!(elsewhere.id, mine.id);
    b.add_invite_to(
        elsewhere.clone(),
        Invite {
            code: "3RTY0000EXPD".into(),
            workspace_id: elsewhere.id,
            revoked: true,
            ..made
        },
    );
    assert_eq!(
        answer(
            &mut b,
            Command::AcceptInvite {
                code: "3RTY-0000-EXPD".into()
            }
        ),
        refused(
            ErrorCode::Invalid,
            "This invite no longer works. Ask Ada Okafor for a new one."
        )
    );
}

#[test]
fn workspaces_are_made_and_listed_like_the_server_does() {
    use crate::backend::WorkspaceKind;
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let answer = |b: &mut MockBackend, command: Command| {
        let id = b.send(command, t);
        match answered(b.poll(t + BASE_RTT)).pop() {
            Some(Event::Reply(got, result)) if got == id => result,
            other => panic!("an answer, got {other:?}"),
        }
    };
    let create = |name: &str| Command::CreateWorkspace {
        name: name.into(),
        kind: WorkspaceKind::Team,
    };
    assert_eq!(
        answer(&mut b, create("  ")),
        refused(ErrorCode::Invalid, "Give the workspace a name.")
    );
    let Ok(Reply::WorkspaceCreated(first)) = answer(&mut b, create(" Book club ")) else {
        panic!("made")
    };
    assert_eq!(
        (first.name.as_str(), first.slug.as_str()),
        ("Book club", "book-club")
    );
    assert_eq!(
        first.default_channel.as_ref().map(|c| c.name.as_str()),
        Some("general")
    );
    let Ok(Reply::WorkspaceCreated(second)) = answer(&mut b, create("Book Club")) else {
        panic!("made")
    };
    assert_eq!(second.slug, "book-club-2");
    let Ok(Reply::MyWorkspaces { workspaces, policy }) = answer(&mut b, Command::FetchMyWorkspaces)
    else {
        panic!("listed")
    };
    assert_eq!(workspaces, vec![first, second]);
    assert!(policy.may_create);
}
#[test]
fn sessions_are_listed_this_device_first_and_revoked() {
    use crate::backend::RevokeTarget;
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let fetch = |b: &mut MockBackend, at: Moment| {
        let id = b.send(Command::FetchSessions, at);
        match b.poll(at + BASE_RTT).pop() {
            Some(Event::Reply(got, Ok(Reply::Sessions(list)))) if got == id => list,
            other => panic!("the list, got {other:?}"),
        }
    };
    let all = fetch(&mut b, t);
    assert_eq!(all.len(), 5);
    assert!(all[0].is_current && all[1..].iter().all(|s| !s.is_current));
    let phone = all[1].id.clone();
    let one = b.send(Command::RevokeSessions(RevokeTarget::One(phone.clone())), t);
    assert_eq!(
        b.poll(t + BASE_RTT),
        [Event::Reply(one, Ok(Reply::SessionsRevoked(1)))]
    );
    let again = b.send(Command::RevokeSessions(RevokeTarget::One(phone)), t);
    assert_eq!(
        b.poll(t + BASE_RTT),
        [Event::Reply(again, Ok(Reply::SessionsRevoked(0)))],
        "idempotent"
    );
    let this = b.send(
        Command::RevokeSessions(RevokeTarget::One(all[0].id.clone())),
        t,
    );
    assert_eq!(
        b.poll(t + BASE_RTT),
        [Event::Reply(this, Ok(Reply::SessionsRevoked(0)))],
        "not this device"
    );
    assert_eq!(fetch(&mut b, t).len(), 4);
    let rest = b.send(Command::RevokeSessions(RevokeTarget::AllOthers), t);
    assert_eq!(
        b.poll(t + BASE_RTT),
        [Event::Reply(rest, Ok(Reply::SessionsRevoked(3)))]
    );
    assert_eq!(fetch(&mut b, t).len(), 1);
}
