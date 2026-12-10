//! Joining: invites to the person, and Discover (C19).

use super::*;

fn to_me(code: &str, workspace: &str) -> PersonalInvite {
    PersonalInvite {
        code: code.into(),
        workspace: id(workspace),
        workspace_name: workspace.into(),
        kind: WorkspaceKind::Team,
        member_count: 3,
        icon_colour: None,
        invited_by: id("mei"),
        invited_by_name: "Mei Chen".into(),
        created_at_ms: 1,
        expires_at_ms: None,
    }
}

#[test]
fn invites_to_the_person_are_fetched_then_kept_fresh() {
    let (mut e, script) = loaded(&[]);
    let Outcome::Sent(fetch) = e.handle(directory(DirectoryIntent::FetchMyInvites), at(1)) else {
        panic!("sent")
    };
    assert_eq!(sent_one(&script), (fetch, commands::my_invites()));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Invitations]);
    assert!(e.invitations().fetching());
    script.say(Event::Reply(
        fetch,
        answer(DirectoryReply::MyInvites(vec![to_me("A", "garden")])),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Invitations]);
    script.say(Event::Pushed(Push::InviteReceived(to_me("B", "attic"))));
    assert_eq!(e.poll(at(3)).topics, [Topic::Invitations]);
    assert_eq!(e.invitations().list().len(), 2);

    // Declined: what's left.
    let Outcome::Sent(decline) = e.handle(
        directory(DirectoryIntent::DeclineInvite { code: "B".into() }),
        at(4),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::DeclineInvite { code: "B".into() })
    );
    e.poll(at(4));
    script.say(Event::Reply(
        decline,
        answer(DirectoryReply::MyInvites(vec![to_me("A", "garden")])),
    ));
    assert_eq!(e.poll(at(5)).topics, [Topic::Outbox, Topic::Invitations]);

    // Asked for once: fetched again on every signed-in connection not
    // resumed (this welcome is a new one).
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(6));
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(sent.contains(&commands::my_invites()), "{sent:?}");
}

#[test]
fn discover_is_asked_and_joining_adds_the_workspace() {
    let (mut e, script) = loaded(&[]);
    let search = |query: String| {
        directory(DirectoryIntent::DiscoverWorkspaces {
            query: DiscoverQuery {
                query,
                ..DiscoverQuery::default()
            },
        })
    };
    assert_eq!(
        e.handle(search("x".repeat(limits::DISCOVER_QUERY_MAX + 1)), at(1)),
        Outcome::Refused(Refusal::Invalid(limits::DISCOVER_QUERY_TOO_LONG.into()))
    );
    for (intent, command) in [
        (
            search("garden".into()),
            DirectoryCommand::DiscoverWorkspaces(DiscoverQuery {
                query: "garden".into(),
                ..DiscoverQuery::default()
            }),
        ),
        (
            directory(DirectoryIntent::PreviewWorkspace {
                workspace: id("garden"),
            }),
            DirectoryCommand::PreviewWorkspace {
                workspace: id("garden"),
            },
        ),
        (
            directory(DirectoryIntent::SetDiscoverHidden {
                workspace: id("garden"),
                hidden: true,
            }),
            DirectoryCommand::SetDiscoverHidden {
                workspace: id("garden"),
                hidden: true,
            },
        ),
        (
            directory(DirectoryIntent::FetchDiscoverHidden {
                before: Some((5, id("garden"))),
                limit: 10,
            }),
            DirectoryCommand::FetchDiscoverHidden {
                before: Some((5, id("garden"))),
                limit: 10,
            },
        ),
    ] {
        assert!(matches!(e.handle(intent, at(1)), Outcome::Sent(_)));
        assert_eq!(sent_one(&script).1, Command::Directory(command));
    }
    e.poll(at(1));

    // An invite to it was waiting: joining drops it.
    script.say(Event::Pushed(Push::InviteReceived(to_me("G", "garden"))));
    e.poll(at(2));
    let Outcome::Sent(join) = e.handle(
        directory(DirectoryIntent::JoinWorkspace {
            workspace: id("garden"),
        }),
        at(3),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::JoinWorkspace {
            workspace: id("garden"),
        })
    );
    e.poll(at(3));
    script.say(Event::Reply(
        join,
        answer(DirectoryReply::Joined(ws("garden"))),
    ));
    assert_eq!(
        e.poll(at(4)).topics,
        [Topic::Outbox, Topic::Workspaces, Topic::Invitations]
    );
    assert_eq!(rail(&e), [id("garden")]);
    assert!(e.invitations().list().is_empty());
}
