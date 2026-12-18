//! Each intent marks exactly the topics it changes, and sends what it
//! should (and nothing when nothing changes).

use kizuna_client_core::backend::{
    ChannelKind, Command, ConversationCommand, DirectoryCommand, Event, HistoryAnchor, Push,
    WorkspaceId, WorkspaceKind,
};
use kizuna_client_engine::{Effect, Intent, Outcome, Topic};
use kizuna_client_store::RECENT;

use crate::support::commands;
use crate::support::*;

fn sorted(mut topics: Vec<Topic>) -> Vec<Topic> {
    topics.sort();
    topics
}

fn team() -> WorkspaceId {
    id("team")
}

fn open(engine: &mut Engine, channel: &str) -> Outcome {
    engine.handle(
        Intent::OpenChannel {
            channel: ch(channel),
        },
        at(1),
    )
}

#[test]
fn opening_a_channel_subscribes_and_loads_its_newest_page() {
    let (mut e, script) = signed_in();
    assert_eq!(open(&mut e, "general"), Outcome::Done);
    let update = e.poll(at(1));
    assert_eq!(
        update.topics,
        [
            Topic::Outbox,
            Topic::Subscriptions,
            Topic::Messages(ch("general"))
        ]
    );
    assert!(update.effects.is_empty() && update.notices.is_empty());
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert_eq!(
        sent,
        [
            commands::subscribe(vec![ch("general")]),
            commands::history(ch("general"), HistoryAnchor::Latest)
        ]
    );
    assert_eq!(e.unanswered(), 2);

    // Again: already open, so nothing changes and nothing goes.
    assert_eq!(open(&mut e, "general"), Outcome::Unchanged);
    quiet(&mut e, at(2));
    assert!(script.take_sent().is_empty());
}

#[test]
fn signed_out_a_channel_opens_without_sending() {
    let (mut e, script) = signed_out();
    assert_eq!(open(&mut e, "general"), Outcome::Done);
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Subscriptions, Topic::Messages(ch("general"))]
    );
    assert!(script.take_sent().is_empty());
}

#[test]
fn a_channel_no_longer_recent_loses_its_window() {
    let (mut e, _) = signed_out();
    for n in 0..=RECENT {
        open(&mut e, &format!("c{n}"));
    }
    e.poll(at(1));
    open(&mut e, "newest");
    assert_eq!(
        e.poll(at(2)).topics,
        sorted(vec![
            Topic::Subscriptions,
            Topic::Messages(ch("newest")),
            Topic::Messages(ch("c0")),
        ])
    );
    assert!(e.messages().window(ch("c0")).is_none());
}

#[test]
fn going_back_to_a_recent_channel_only_changes_which_is_open() {
    let (mut e, script) = signed_in();
    open(&mut e, "general");
    open(&mut e, "random");
    e.poll(at(1));
    script.take_sent();
    assert_eq!(open(&mut e, "general"), Outcome::Done);
    assert_eq!(e.poll(at(2)).topics, [Topic::Subscriptions]);
    // The same channels: no new subscription, and the window is kept.
    assert!(script.take_sent().is_empty());
}

#[test]
fn fetching_channels_shows_loading_once() {
    let (mut e, script) = signed_in();
    let first = e.handle(Intent::FetchChannels { workspace: team() }, at(1));
    assert_eq!(first, Outcome::Sent(1));
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Outbox, Topic::Channels(team())]
    );
    assert!(e.channels().fetching(team()));
    // Again while on its way: a new command, still loading.
    assert_eq!(
        e.handle(Intent::FetchChannels { workspace: team() }, at(2)),
        Outcome::Sent(2)
    );
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox]);
    assert_eq!(script.take_sent().len(), 2);
}

#[test]
fn refreshing_workspaces_needs_someone_signed_in_and_nothing_on_its_way() {
    let (mut e, script) = signed_in();
    assert_eq!(e.handle(Intent::RefreshWorkspaces, at(1)), Outcome::Sent(1));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Workspaces]);
    assert_eq!(
        e.handle(Intent::RefreshWorkspaces, at(2)),
        Outcome::Unchanged
    );
    quiet(&mut e, at(2));
    assert_eq!(script.take_sent(), [(1, commands::my_workspaces())]);

    let (mut e, script) = signed_out();
    assert_eq!(
        e.handle(Intent::RefreshWorkspaces, at(1)),
        Outcome::Unchanged
    );
    quiet(&mut e, at(1));
    assert!(script.take_sent().is_empty());
}

#[test]
fn a_command_counts_as_unanswered() {
    let (mut e, script) = signed_in();
    let sent = e.handle(
        Intent::FetchInvites {
            workspace: id("team"),
        },
        at(1),
    );
    assert_eq!(sent, Outcome::Sent(1));
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox]);
    assert_eq!((e.unanswered(), e.waiting()), (1, 0));
    assert_eq!(script.take_sent(), [(1, commands::invites(id("team")))]);
}

#[test]
fn retry_now_changes_nothing_shown() {
    let (mut e, script) = signed_in();
    assert_eq!(e.handle(Intent::RetryNow, at(1)), Outcome::Done);
    quiet(&mut e, at(1));
    assert_eq!(script.0.borrow().retries, 1);
}

#[test]
fn signing_out_forgets_everything_of_the_person() {
    let (mut e, script) = signed_in();
    e.handle(Intent::RefreshWorkspaces, at(1));
    e.handle(Intent::FetchChannels { workspace: team() }, at(1));
    open(&mut e, "general");
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("random", 3))));
    e.poll(at(1));

    assert_eq!(e.handle(Intent::SignOut, at(2)), Outcome::Done);
    let update = e.poll(at(2));
    assert_eq!(
        update.topics,
        sorted(vec![
            Topic::Account,
            Topic::People,
            Topic::Workspaces,
            Topic::Channels(team()),
            Topic::Subscriptions,
            Topic::Messages(ch("general")),
            Topic::Head(ch("random")),
        ])
    );
    assert_eq!(
        update.effects,
        [
            Effect::ForgetAccountState,
            Effect::ForgetSession,
            Effect::EndSession { account: account() }
        ]
    );
    assert!(e.account().is_none() && e.people().me().is_none());
    assert_eq!(script.0.borrow().session, Some(None), "goes on signed out");

    // Again: nobody to sign out, but what was left is wiped.
    assert_eq!(e.handle(Intent::SignOut, at(3)), Outcome::Done);
    let update = e.poll(at(3));
    assert!(update.topics.is_empty());
    assert_eq!(update.effects, [Effect::ForgetAccountState]);
}

#[test]
fn the_simulation_has_nobody_to_sign_out() {
    let (mut e, script) = engine_in(connected(), Mode::Sample);
    assert_eq!(e.handle(Intent::SignOut, at(1)), Outcome::Unchanged);
    quiet(&mut e, at(1));
    assert_eq!(script.0.borrow().session, None);
}

#[test]
fn a_signed_in_id_that_is_not_a_uuid_is_logged_and_nobody_is_known() {
    let mut bad = account();
    bad.principal.id = "not-a-uuid".into();
    let script = Script::new(connected());
    let mut e = Engine::new(Box::new(script), Mode::Live { account: Some(bad) });
    let update = e.poll(at(0));
    assert!(update.topics.is_empty(), "where it starts: no change");
    assert!(matches!(update.effects.as_slice(), [Effect::Warn(_)]));
    assert!(e.people().me().is_none());
}

#[test]
fn making_things_and_invites_each_send_their_one_command() {
    let (mut e, script) = signed_in();
    let team: WorkspaceId = id("team");
    let category = Some(id("projects"));
    let cases = [
        (
            Intent::CreateChannel {
                workspace: team,
                name: "plan".into(),
                kind: ChannelKind::Forum,
                category,
                topic: "Next year".into(),
                private: false,
                members: Vec::new(),
            },
            Command::Conversation(ConversationCommand::CreateChannel {
                workspace: team,
                name: "plan".into(),
                kind: ChannelKind::Forum,
                category,
                private: false,
                topic: "Next year".into(),
                members: Vec::new(),
            }),
        ),
        (
            Intent::CreateChannel {
                workspace: team,
                name: "budget".into(),
                kind: ChannelKind::Text,
                category: None,
                topic: String::new(),
                private: true,
                members: vec![id("kenji")],
            },
            Command::Conversation(ConversationCommand::CreateChannel {
                workspace: team,
                name: "budget".into(),
                kind: ChannelKind::Text,
                category: None,
                private: true,
                topic: String::new(),
                members: vec![id("kenji")],
            }),
        ),
        (
            Intent::CreateCategory {
                workspace: team,
                name: "Projects".into(),
            },
            Command::Conversation(ConversationCommand::CreateCategory {
                workspace: team,
                name: "Projects".into(),
            }),
        ),
        (
            Intent::CreateWorkspace {
                name: "Club".into(),
                kind: WorkspaceKind::Community,
            },
            Command::Directory(DirectoryCommand::CreateWorkspace {
                name: "Club".into(),
                kind: WorkspaceKind::Community,
            }),
        ),
        (
            Intent::CreateInvite {
                workspace: team,
                expires_in_s: 60,
                max_uses: 5,
            },
            Command::Directory(DirectoryCommand::CreateInvite {
                workspace: team,
                expires_in_s: 60,
                max_uses: 5,
            }),
        ),
        (
            Intent::FetchInvites { workspace: team },
            Command::Directory(DirectoryCommand::FetchInvites { workspace: team }),
        ),
        (
            Intent::RevokeInvite {
                workspace: team,
                code: "ABCD".into(),
            },
            Command::Directory(DirectoryCommand::RevokeInvite {
                workspace: team,
                code: "ABCD".into(),
            }),
        ),
        (
            Intent::AcceptInvite {
                code: "ABCD".into(),
            },
            Command::Directory(DirectoryCommand::AcceptInvite {
                code: "ABCD".into(),
            }),
        ),
    ];
    for (intent, command) in cases {
        let Outcome::Sent(sent) = e.handle(intent, at(1)) else {
            panic!("sent")
        };
        assert_eq!(e.poll(at(1)).topics, [Topic::Outbox], "unanswered");
        assert_eq!(script.take_sent(), [(sent, command)]);
    }
}
