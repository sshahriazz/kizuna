//! The directory (C19), scripted: changing, ordering and leaving
//! workspaces, members, personal invites and Discover. Each intent sends
//! the command spelled out here, checked first by the contract's rules
//! where it has one; each answer and push marks exactly the topics whose
//! state it changed.

use kizuna_client_core::backend::directory::limits;
use kizuna_client_core::backend::{
    ChannelList, ConversationReply, Departure, DirectoryCommand, DirectoryReply, DiscoverQuery,
    ErrorCode, MemberLeft, MemberQuery, PersonalInvite, Push, Refusal, Reply, Workspace,
    WorkspaceAbout, WorkspaceChange, WorkspaceChannels, WorkspaceId, WorkspaceKind,
    WorkspacePolicy, WorkspaceVisibility,
};
use kizuna_client_engine::{DirectoryIntent, Intent, Outcome, Topic};

use super::retry::api;
use crate::support::commands;
use crate::support::*;

mod joining;

fn directory(intent: DirectoryIntent) -> Intent {
    Intent::Directory(intent)
}

fn answer(r: DirectoryReply) -> Result<Reply, kizuna_client_core::backend::BackendError> {
    Ok(Reply::Directory(r))
}

fn ws(name: &str) -> Workspace {
    Workspace {
        id: id(name),
        slug: name.into(),
        name: name.into(),
        kind: WorkspaceKind::Community,
        owner_id: ada(),
        default_channel: None,
        member_count: 3,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: WorkspaceAbout::default(),
    }
}

fn rail(e: &Engine) -> Vec<WorkspaceId> {
    e.workspaces().list().iter().map(|w| w.id).collect()
}

/// Signed in, `names` the person's workspaces, the wire read.
fn loaded(names: &[&str]) -> (Engine, Script) {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(0));
    let fetch = script
        .take_sent()
        .into_iter()
        .find(|(_, c)| *c == commands::my_workspaces())
        .map(|(id, _)| id)
        .unwrap();
    script.say(Event::Reply(
        fetch,
        answer(DirectoryReply::MyWorkspaces {
            workspaces: names.iter().map(|n| ws(n)).collect(),
            policy: WorkspacePolicy {
                admins_only: false,
                may_create: true,
            },
        }),
    ));
    e.poll(at(0));
    script.take_sent();
    (e, script)
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

#[test]
fn a_workspace_s_settings_and_owner_change_by_their_answer() {
    let (mut e, script) = loaded(&["club"]);
    let mut bad = WorkspaceChange::of(id("club"));
    bad.icon_colour = Some(Some(limits::ICON_COLOURS));
    assert_eq!(
        e.handle(
            directory(DirectoryIntent::UpdateWorkspace { change: bad }),
            at(1)
        ),
        Outcome::Refused(Refusal::Invalid(limits::BAD_ICON_COLOUR.into()))
    );
    let mut change = WorkspaceChange::of(id("club"));
    change.description = Some("We read.".into());
    let Outcome::Sent(update) = e.handle(
        directory(DirectoryIntent::UpdateWorkspace {
            change: change.clone(),
        }),
        at(1),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::UpdateWorkspace(change))
    );
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox]);
    let mut now = ws("club");
    now.about.description = "We read.".into();
    script.say(Event::Reply(
        update,
        answer(DirectoryReply::WorkspaceUpdated(now)),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Workspaces]);
    assert_eq!(
        e.workspaces().get(id("club")).unwrap().about.description,
        "We read."
    );

    let Outcome::Sent(_) = e.handle(
        directory(DirectoryIntent::TransferOwnership {
            workspace: id("club"),
            to: id("mei"),
        }),
        at(3),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::TransferOwnership {
            workspace: id("club"),
            to: id("mei"),
        })
    );
    e.poll(at(3));
    // Pushed to every member (no membership in it: kept).
    let handed = Workspace {
        owner_id: id("mei"),
        joined_at_ms: 0,
        ..ws("club")
    };
    script.say(Event::Pushed(Push::WorkspaceUpdated(handed)));
    assert_eq!(e.poll(at(4)).topics, [Topic::Workspaces]);
    let club = e.workspaces().get(id("club")).unwrap();
    assert_eq!((club.owner_id, club.joined_at_ms), (id("mei"), 1));
}

#[test]
fn the_rail_moves_at_once_and_a_refusal_fetches_it_again() {
    let (mut e, script) = loaded(&["a", "b", "c"]);
    let reorder = |order: &[&str]| {
        directory(DirectoryIntent::ReorderWorkspaces {
            order: order.iter().map(|n| id(n)).collect(),
        })
    };
    let Outcome::Sent(first) = e.handle(reorder(&["c"]), at(1)) else {
        panic!("sent")
    };
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Workspaces]);
    assert_eq!(rail(&e), ["c", "a", "b"].map(id));
    // The whole rail goes.
    assert_eq!(
        sent_one(&script),
        (
            first,
            commands::reorder_workspaces(["c", "a", "b"].map(id).to_vec())
        )
    );
    assert_eq!(
        e.handle(reorder(&["c", "a"]), at(2)),
        Outcome::Unchanged,
        "so already"
    );
    // Refused for good: the server's order comes back.
    script.say(Event::Reply(first, Err(api(ErrorCode::Invalid))));
    e.poll(at(3));
    assert_eq!(sent_one(&script).1, commands::my_workspaces());
    // Another device's move.
    script.say(Event::Pushed(Push::WorkspacesReordered(vec![id("b")])));
    assert_eq!(e.poll(at(4)).topics, [Topic::Workspaces]);
    assert_eq!(rail(&e), ["b", "c", "a"].map(id));
}

/// A move waiting to go again goes only while it is the latest.
#[test]
fn only_the_latest_move_goes_again() {
    let (mut e, script) = loaded(&["a", "b"]);
    let reorder = |first: &str| {
        directory(DirectoryIntent::ReorderWorkspaces {
            order: vec![id(first)],
        })
    };
    let Outcome::Sent(first) = e.handle(reorder("b"), at(0)) else {
        panic!("sent")
    };
    e.poll(at(0));
    script.take_sent();
    let down = api(ErrorCode::Unavailable);
    script.say(Event::Reply(first, Err(down.clone())));
    e.poll(at(10));
    e.poll(at(1_010));
    assert_eq!(
        sent_one(&script),
        (
            first,
            commands::reorder_workspaces(["b", "a"].map(id).to_vec())
        )
    );
    script.say(Event::Reply(first, Err(down.clone())));
    e.poll(at(1_020));
    let Outcome::Sent(second) = e.handle(reorder("a"), at(1_030)) else {
        panic!("sent")
    };
    e.poll(at(1_030));
    script.take_sent();
    let update = e.poll(at(10_000));
    assert!(
        update
            .notices
            .contains(&kizuna_client_engine::Notice::Replied(first, Err(down)))
    );
    assert!(script.take_sent().is_empty(), "not sent again");
    assert_ne!(first, second);
}

#[test]
fn leaving_or_losing_a_workspace_forgets_it_and_its_channels() {
    let (mut e, script) = loaded(&["a", "b", "c"]);
    // Its channels were loaded.
    for name in ["a", "b"] {
        let Outcome::Sent(fetch) = e.handle(
            Intent::FetchChannels {
                workspace: id(name),
            },
            at(1),
        ) else {
            panic!("sent")
        };
        script.say(Event::Reply(
            fetch,
            Ok(Reply::Conversation(ConversationReply::Channels(
                WorkspaceChannels {
                    workspace_id: id(name),
                    categories: Vec::new(),
                    channels: Vec::new(),
                    channel_list: ChannelList::All,
                    may_create_channels: true,
                    may_create_categories: true,
                },
            ))),
        ));
    }
    e.poll(at(1));
    script.take_sent();
    let Outcome::Sent(leave) = e.handle(
        directory(DirectoryIntent::LeaveWorkspace { workspace: id("a") }),
        at(2),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::LeaveWorkspace { workspace: id("a") })
    );
    e.poll(at(2));
    let left = |name: &str, departure| MemberLeft {
        workspace: id(name),
        person: ada(),
        departure,
        reason: String::new(),
        member_count: 2,
    };
    script.say(Event::Reply(
        leave,
        answer(DirectoryReply::Left(left("a", Departure::Left))),
    ));
    assert_eq!(
        e.poll(at(3)).topics,
        [Topic::Outbox, Topic::Workspaces, Topic::Channels(id("a"))]
    );
    assert!(e.channels().get(id("a")).is_none());
    // Kicked from another: pushed.
    script.say(Event::Pushed(Push::MemberLeft(left(
        "b",
        Departure::Kicked,
    ))));
    assert_eq!(
        e.poll(at(4)).topics,
        [Topic::Workspaces, Topic::Channels(id("b"))]
    );
    assert_eq!(rail(&e), [id("c")]);
    // Gone already: nothing changes.
    script.say(Event::Pushed(Push::MemberLeft(left(
        "b",
        Departure::Kicked,
    ))));
    quiet(&mut e, at(5));
}

#[test]
fn members_kicks_and_invites_are_asked_and_checked() {
    let (mut e, script) = loaded(&["club"]);
    let kick = |reason: String| {
        directory(DirectoryIntent::KickMember {
            workspace: id("club"),
            person: id("mei"),
            reason,
        })
    };
    assert_eq!(
        e.handle(kick("x".repeat(limits::REASON_MAX + 1)), at(1)),
        Outcome::Refused(Refusal::Invalid(limits::REASON_TOO_LONG.into()))
    );
    assert!(matches!(
        e.handle(kick("Spam".into()), at(1)),
        Outcome::Sent(_)
    ));
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::KickMember {
            workspace: id("club"),
            person: id("mei"),
            reason: "Spam".into(),
        })
    );
    let query = MemberQuery {
        query: "me".into(),
        ..MemberQuery::everyone(id("club"))
    };
    assert!(matches!(
        e.handle(
            directory(DirectoryIntent::FetchMembers {
                query: query.clone()
            }),
            at(1)
        ),
        Outcome::Sent(_)
    ));
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::FetchMembers(query))
    );
    let invite = |people: Vec<PersonId>| {
        directory(DirectoryIntent::InviteMembers {
            workspace: id("club"),
            people,
        })
    };
    assert_eq!(
        e.handle(invite(Vec::new()), at(1)),
        Outcome::Refused(Refusal::Invalid(limits::BAD_INVITEES.into()))
    );
    assert!(matches!(
        e.handle(invite(vec![id("mei")]), at(1)),
        Outcome::Sent(_)
    ));
    assert_eq!(
        sent_one(&script).1,
        Command::Directory(DirectoryCommand::InviteMembers {
            workspace: id("club"),
            people: vec![id("mei")],
        })
    );
    // Their answers are the dialogs': only the outbox moves.
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox]);
}
