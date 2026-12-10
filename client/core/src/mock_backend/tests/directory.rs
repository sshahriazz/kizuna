//! Workspaces, invites and sessions.

use crate::time::Moment;

use super::*;
use crate::backend::{IdentityCommand, IdentityReply, Invite, WorkspaceKind};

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
    let Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(mine))) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::CreateWorkspace {
            name: "Book club".into(),
            kind: WorkspaceKind::Community,
        }),
    ) else {
        panic!("made")
    };
    // Only the offered choices.
    assert!(
        answer(
            &mut b,
            Command::Directory(DirectoryCommand::CreateInvite {
                workspace: mine.id,
                expires_in_s: 5,
                max_uses: 0
            })
        )
        .is_err()
    );
    let Ok(Reply::Directory(DirectoryReply::Invite(made))) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::CreateInvite {
            workspace: mine.id,
            expires_in_s: 3_600,
            max_uses: 1,
        }),
    ) else {
        panic!("an invite")
    };
    assert_eq!(made.uses_label(), "0 / 1");
    let Ok(Reply::Directory(DirectoryReply::Invites(list))) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::FetchInvites { workspace: mine.id }),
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
            workspace_id: theirs.id,
            max_uses: Some(1),
            ..made.clone()
        },
    );
    let Ok(Reply::Directory(DirectoryReply::Joined(joined))) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::AcceptInvite {
            code: "https://x.example/invite/8xk2-pq7m-4d9r".into(),
        }),
    ) else {
        panic!("joined")
    };
    assert_eq!((joined.name.as_str(), joined.member_count), ("Garden", 5));
    assert!(matches!(
        answer(
            &mut b,
            Command::Directory(DirectoryCommand::AcceptInvite {
                code: display_code("8XK2PQ7M4D9R")
            })
        ),
        Ok(Reply::Directory(DirectoryReply::Joined(_)))
    ));
    let Ok(Reply::Directory(DirectoryReply::Invite(revoked))) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::RevokeInvite {
            workspace: mine.id,
            code: made.code.clone(),
        }),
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
            Command::Directory(DirectoryCommand::AcceptInvite {
                code: "3RTY-0000-EXPD".into()
            })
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
    let create = |name: &str| {
        Command::Directory(DirectoryCommand::CreateWorkspace {
            name: name.into(),
            kind: WorkspaceKind::Team,
        })
    };
    assert_eq!(
        answer(&mut b, create("  ")),
        refused(ErrorCode::Invalid, "Give the workspace a name.")
    );
    let Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(first))) =
        answer(&mut b, create(" Book club "))
    else {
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
    let Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(second))) =
        answer(&mut b, create("Book Club"))
    else {
        panic!("made")
    };
    assert_eq!(second.slug, "book-club-2");
    let Ok(Reply::Directory(DirectoryReply::MyWorkspaces { workspaces, policy })) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::FetchMyWorkspaces),
    ) else {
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
        let id = b.send(Command::Identity(IdentityCommand::FetchSessions), at);
        match b.poll(at + BASE_RTT).pop() {
            Some(Event::Reply(got, Ok(Reply::Identity(IdentityReply::Sessions(list)))))
                if got == id =>
            {
                list
            }
            other => panic!("the list, got {other:?}"),
        }
    };
    let all = fetch(&mut b, t);
    assert_eq!(all.len(), 5);
    assert!(all[0].is_current && all[1..].iter().all(|s| !s.is_current));
    let phone = all[1].id;
    let one = b.send(
        Command::Identity(IdentityCommand::RevokeSessions(RevokeTarget::One(phone))),
        t,
    );
    // This connection hears the session end (C32: as the server tells
    // every session of the person's).
    assert_eq!(
        b.poll(t + BASE_RTT),
        [
            Event::Reply(one, Ok(Reply::Identity(IdentityReply::SessionsRevoked(1)))),
            Event::Pushed(crate::backend::Push::SessionRevoked { id: phone })
        ]
    );
    let again = b.send(
        Command::Identity(IdentityCommand::RevokeSessions(RevokeTarget::One(phone))),
        t,
    );
    assert_eq!(
        b.poll(t + BASE_RTT),
        [Event::Reply(
            again,
            Ok(Reply::Identity(IdentityReply::SessionsRevoked(0)))
        )],
        "idempotent"
    );
    let this = b.send(
        Command::Identity(IdentityCommand::RevokeSessions(RevokeTarget::One(
            all[0].id,
        ))),
        t,
    );
    assert_eq!(
        b.poll(t + BASE_RTT),
        [Event::Reply(
            this,
            Ok(Reply::Identity(IdentityReply::SessionsRevoked(0)))
        )],
        "not this device"
    );
    assert_eq!(fetch(&mut b, t).len(), 4);
    let rest = b.send(
        Command::Identity(IdentityCommand::RevokeSessions(RevokeTarget::AllOthers)),
        t,
    );
    let events = b.poll(t + BASE_RTT);
    assert_eq!(
        events.first(),
        Some(&Event::Reply(
            rest,
            Ok(Reply::Identity(IdentityReply::SessionsRevoked(3)))
        ))
    );
    let ended: Vec<_> = all[2..]
        .iter()
        .map(|s| Event::Pushed(crate::backend::Push::SessionRevoked { id: s.id }))
        .collect();
    assert_eq!(events.get(1..), Some(ended.as_slice()), "each one heard");
    assert_eq!(fetch(&mut b, t).len(), 1);
}

#[test]
fn preferences_change_by_the_contract_s_rules() {
    use crate::backend::preferences::{BAD_TEXT_SIZE, Density};
    use crate::backend::{Preferences, PreferencesPatch};
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let answer = |b: &mut MockBackend, command: IdentityCommand| {
        let id = b.send(Command::Identity(command), t);
        match answered(b.poll(t + BASE_RTT)).pop() {
            Some(Event::Reply(got, result)) if got == id => result,
            other => panic!("an answer, got {other:?}"),
        }
    };
    let prefs = |result: Result<Reply, BackendError>| match result {
        Ok(Reply::Identity(
            IdentityReply::Preferences(p) | IdentityReply::Synced { preferences: p, .. },
        )) => p,
        other => panic!("preferences, got {other:?}"),
    };
    // Never changed: the defaults, version 0.
    let start = prefs(answer(&mut b, IdentityCommand::FetchPreferences));
    assert_eq!(start, Preferences::default());
    let mut compact = PreferencesPatch::default();
    compact.set.0.density = Some(Density::Compact.into());
    let now = prefs(answer(
        &mut b,
        IdentityCommand::UpdatePreferences(compact.clone()),
    ));
    assert_eq!((now.density(), now.version), (Density::Compact, 1));
    // Again: nothing changes, nothing is written.
    let same = prefs(answer(&mut b, IdentityCommand::UpdatePreferences(compact)));
    assert_eq!(same.version, 1);
    // A rule broken: the server's code and words, and nothing written.
    let mut huge = PreferencesPatch::default();
    huge.set.0.text_size_percent = Some(400);
    assert_eq!(
        answer(&mut b, IdentityCommand::UpdatePreferences(huge)),
        Err(BackendError::Api(ApiError::new(
            ErrorCode::Invalid,
            BAD_TEXT_SIZE
        )))
    );
    assert_eq!(
        prefs(answer(&mut b, IdentityCommand::FetchPreferences)).version,
        1
    );
}
