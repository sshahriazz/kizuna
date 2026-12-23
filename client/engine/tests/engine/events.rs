//! Each backend event marks exactly the topics it changes.

use kizuna_client_core::backend::{
    ApiError, BackendError, DirectoryReply, ErrorCode, Push, Reply, SignedOutReason, WorkspaceId,
    WorkspacePolicy,
};
use kizuna_client_engine::{Effect, Intent, Notice, Outcome, Topic};
use kizuna_client_store::MessageKey;

use crate::support::commands;
use crate::support::*;

fn team() -> WorkspaceId {
    id("team")
}

fn announced(update: &Update) -> Vec<(&str, bool)> {
    update
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Announce { text, urgent, .. } => Some((text.as_str(), *urgent)),
            _ => None,
        })
        .collect()
}

/// A failure the retry policy doesn't retry: the answer at once.
fn down() -> Result<Reply, BackendError> {
    Err(ApiError::new(ErrorCode::NotFound, "down").into())
}

#[test]
fn the_first_connection_is_quiet_news() {
    let (mut e, script) = engine_in(
        Status::Connecting,
        Mode::Live {
            account: Some(account()),
        },
    );
    script.say(Event::Status(connected()));
    let update = e.poll(at(300));
    assert_eq!(update.topics, [Topic::Connection]);
    assert!(
        update.effects.is_empty(),
        "nothing to say: it never dropped"
    );
    assert!(e.status().is_connected() && !e.was_down());
}

#[test]
fn losing_and_regaining_the_connection_is_heard() {
    let (mut e, script) = signed_in();
    let lost = |attempt| Status::Reconnecting {
        attempt,
        retry_at: at(5_000),
    };
    script.say(Event::Status(lost(1)));
    let update = e.poll(at(1));
    assert_eq!(update.topics, [Topic::Connection]);
    assert_eq!(
        announced(&update),
        [("Lost the connection to the server. Reconnecting…", false)]
    );
    assert!(e.was_down());

    script.say(Event::Status(lost(2)));
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Connection]);
    assert!(update.effects.is_empty(), "said once");

    script.say(Event::Status(connected()));
    let update = e.poll(at(3));
    assert_eq!(update.topics, [Topic::Connection]);
    assert_eq!(announced(&update), [("Connected again.", false)]);
    assert!(!e.was_down());

    // The same status again is no change.
    script.say(Event::Status(connected()));
    quiet(&mut e, at(4));
}

/// Coming back online counts your messages waiting, not the fetches.
#[test]
fn back_online_counts_only_messages_waiting() {
    let (mut e, script) = signed_in();
    script.say(Event::Status(Status::Offline));
    e.poll(at(1));
    let Outcome::Sent(invites) = e.handle(
        Intent::FetchInvites {
            workspace: id("team"),
        },
        at(2),
    ) else {
        panic!("sent")
    };
    write(&mut e, at(2));
    e.poll(at(2));
    script.say(Event::Queued(invites));
    script.say(Event::Queued(invites + 1));
    e.poll(at(3));
    assert_eq!(e.waiting(), 2);
    script.say(Event::Status(connected()));
    let update = e.poll(at(4));
    assert_eq!(
        announced(&update),
        [("Connected again. Sending 1 waiting message.", false)]
    );
}

#[test]
fn commands_wait_offline_and_go_out_on_connecting() {
    let (mut e, script) = signed_in();
    script.say(Event::Status(Status::Offline));
    let update = e.poll(at(1));
    assert_eq!(update.topics, [Topic::Connection]);
    assert_eq!(announced(&update).len(), 1);

    let Outcome::Sent(invites) = e.handle(
        Intent::FetchInvites {
            workspace: id("team"),
        },
        at(2),
    ) else {
        panic!("sent")
    };
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox]);
    assert!(!e.is_waiting(invites), "not yet queued");
    script.say(Event::Queued(invites));
    assert_eq!(e.poll(at(3)).topics, [Topic::Outbox]);
    assert_eq!((e.waiting(), e.unanswered()), (1, 1));
    assert!(e.is_waiting(invites), "its dialog says it goes when back");
    assert!(!e.is_waiting(invites + 1), "only it");

    script.say(Event::Status(connected()));
    let update = e.poll(at(4));
    assert_eq!(update.topics, [Topic::Connection, Topic::Outbox]);
    // A fetch waiting isn't a message.
    assert_eq!(announced(&update), [("Connected again.", false)]);
    assert_eq!((e.waiting(), e.unanswered()), (0, 1));
    assert!(!e.is_waiting(invites), "on its way now");
}

#[test]
fn the_workspaces_reply_changes_the_workspaces() {
    let (mut e, script) = signed_in();
    e.handle(Intent::RefreshWorkspaces, at(1));
    e.poll(at(1));
    let reply = Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
        workspaces: Vec::new(),
        policy: WorkspacePolicy {
            admins_only: false,
            may_create: true,
        },
    }));
    script.say(Event::Reply(1, reply.clone()));
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Outbox, Topic::Workspaces]);
    assert_eq!(update.notices, [Notice::Replied(1, reply)]);
    assert!(e.workspaces().loaded() && e.unanswered() == 0);
}

#[test]
fn a_failed_channel_fetch_changes_only_that_workspace() {
    let (mut e, script) = signed_in();
    e.handle(Intent::FetchChannels { workspace: team() }, at(1));
    e.poll(at(1));
    script.say(Event::Reply(1, down()));
    assert_eq!(
        e.poll(at(2)).topics,
        [Topic::Outbox, Topic::Channels(team())]
    );
    assert_eq!(e.channels().error(team()), Some("down"));
}

#[test]
fn a_reply_to_nothing_asked_changes_nothing() {
    let (mut e, script) = signed_in();
    script.say(Event::Reply(99, Ok(Reply::Pong)));
    let update = e.poll(at(1));
    assert!(update.topics.is_empty() && update.effects.is_empty());
    assert_eq!(update.notices, [Notice::Replied(99, Ok(Reply::Pong))]);
}

#[test]
fn going_too_fast_says_slow_down_until_the_wait_is_over() {
    let (mut e, script) = signed_in();
    write(&mut e, at(0));
    e.poll(at(0));
    let mut refused = ApiError::new(ErrorCode::RateLimited, "Slow down.");
    refused.retry_after = Some(Duration::from_millis(1_500));
    script.say(Event::Reply(1, Err(refused.into())));
    let update = e.poll(at(100));
    // Still unanswered: it goes again by itself when the wait ends.
    assert_eq!(update.topics, [Topic::SlowDown]);
    assert!(update.notices.is_empty());
    assert_eq!(
        announced(&update),
        [("Slow down. You can send again in 2 seconds.", true)]
    );
    assert_eq!(update.next_wake, Some(at(1_600)), "wakes when it ends");
    assert_eq!(e.slow_down(at(100)), Some(Duration::from_millis(1_500)));
    assert_eq!(e.unanswered(), 1);
    script.take_sent();

    // Nothing changes until then; then it ends, by itself, and the
    // command goes again under its id.
    quiet(&mut e, at(1_000));
    let update = e.poll(at(1_600));
    assert_eq!(update.topics, [Topic::SlowDown]);
    assert_eq!((e.slow_down(at(1_600)), update.next_wake), (None, None));
    assert_eq!(
        script.take_sent(),
        [(1, commands::send_message(ch("general"), "hi"))]
    );
}

/// Sends "hi" to `general`.
fn write(e: &mut Engine, now: Moment) {
    assert!(matches!(
        e.handle(
            Intent::SendMessage {
                workspace: id("team"),
                channel: ch("general"),
                text: "hi".into(),
                written_at_ms: 1,
            },
            now,
        ),
        Outcome::Posted(_)
    ));
}

#[test]
fn a_signed_in_welcome_fetches_the_workspaces_and_preferences_again() {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    let update = e.poll(at(1));
    assert_eq!(
        update.topics,
        [
            Topic::Connection,
            Topic::Outbox,
            Topic::People,
            Topic::Workspaces,
            Topic::Preferences
        ]
    );
    assert_eq!(update.notices, [Notice::Welcomed(welcome(true))]);
    assert_eq!(
        script.take_sent(),
        [
            (1, commands::my_workspaces()),
            (2, commands::preferences()),
            // Your own profile (your picture and colour; G39).
            (3, commands::profiles(vec![ada()])),
        ]
    );
    assert_eq!(e.server(), Some(&welcome(true)));

    // Signed out: who the server is, nothing to fetch.
    let (mut e, script) = signed_out();
    script.say(Event::Welcome(welcome(false)));
    let update = e.poll(at(1));
    assert_eq!(update.topics, [Topic::Connection]);
    assert_eq!(update.notices, [Notice::Welcomed(welcome(false))]);
    assert!(script.take_sent().is_empty());
}

/// C11: pushes were left out (the app fell behind, or the server said
/// so). On the same connection, a resync asks for exactly what a new
/// signed-in connection would, with no welcome.
#[test]
fn a_resync_fetches_again_what_a_signed_in_welcome_does() {
    // Welcomed, with a channel open.
    let opened = || {
        let (mut e, script) = signed_in();
        script.say(Event::Welcome(welcome(true)));
        e.handle(
            Intent::OpenChannel {
                channel: ch("general"),
            },
            at(1),
        );
        e.poll(at(1));
        script.take_sent();
        (e, script)
    };
    let (mut e, script) = opened();
    script.say(Event::Welcome(welcome(true)));
    let welcomed = e.poll(at(2));
    let after_welcome = script.take_sent();

    let (mut e, script) = opened();
    script.say(Event::Resync);
    let resynced = e.poll(at(2));
    assert!(!after_welcome.is_empty());
    assert_eq!(script.take_sent(), after_welcome, "the same commands");
    assert_eq!(welcomed.notices, [Notice::Welcomed(welcome(true))]);
    assert!(resynced.notices.is_empty(), "no new connection");
    // The same topics: the connection's too, as how it last caught up
    // changed (O1).
    assert_eq!(resynced.topics, welcomed.topics);
    assert_eq!(
        e.last_sync(),
        Some(kizuna_client_engine::SyncKind::Resynced)
    );
}

/// Down, the next connection's welcome fetches it all; signed out, there
/// is nothing to fetch: a resync then sends nothing.
#[test]
fn a_resync_while_down_or_signed_out_sends_nothing() {
    let (mut e, script) = signed_in();
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    script.take_sent();
    script.say(Event::Status(Status::Reconnecting {
        attempt: 1,
        retry_at: at(500),
    }));
    script.say(Event::Resync);
    e.poll(at(2));
    assert!(script.take_sent().is_empty());

    let (mut e, script) = signed_out();
    script.say(Event::Welcome(welcome(false)));
    script.say(Event::Resync);
    e.poll(at(1));
    assert!(script.take_sent().is_empty());
}

#[test]
fn update_required_shows_until_a_connection_is_taken() {
    let (mut e, script) = signed_out();
    script.say(Event::UpdateRequired {
        min_client_version: "9.0.0".into(),
        release_url: "https://example.org/release".into(),
    });
    let update = e.poll(at(1));
    assert_eq!(update.topics, [Topic::Connection]);
    assert_eq!(
        update.notices,
        [Notice::UpdateRequired(
            kizuna_client_engine::UpdateRequired {
                min_client_version: "9.0.0".into(),
                release_url: "https://example.org/release".into(),
            }
        )],
        "the update screen, once"
    );
    assert_eq!(
        e.update_required().map(|u| u.min_client_version.as_str()),
        Some("9.0.0")
    );
    script.say(Event::Welcome(welcome(false)));
    assert_eq!(e.poll(at(2)).topics, [Topic::Connection]);
    assert!(e.update_required().is_none());
}

#[test]
fn a_message_pushed_to_an_open_channel_shows_and_asks_for_its_author() {
    let (mut e, script) = signed_in();
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    script.take_sent();
    let posted = message("general", 1, id("mei"));
    script.say(Event::Pushed(Push::MessagePosted(
        Box::new(posted.clone()),
        None,
    )));
    let update = e.poll(at(2));
    assert_eq!(
        update.topics,
        [
            Topic::Outbox,
            Topic::People,
            Topic::Messages(ch("general")),
            // Known not saved (G37: a later save is pushed too).
            Topic::Saved
        ]
    );
    assert_eq!(
        update.notices,
        [Notice::Arrived {
            channel: ch("general"),
            added: vec![MessageKey::Server(posted.id)]
        }]
    );
    assert!(
        script
            .take_sent()
            .into_iter()
            .any(|(_, c)| c == commands::profiles(vec![id("mei")]))
    );
    assert!(e.people().pending(id("mei")));
}

#[test]
fn a_head_moving_on_changes_only_that_head() {
    let (mut e, script) = signed_in();
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("random", 5))));
    assert_eq!(e.poll(at(1)).topics, [Topic::Head(ch("random"))]);
    // An older one never moves it back.
    script.say(Event::Pushed(Push::ChannelHeadAdvanced(head("random", 4))));
    quiet(&mut e, at(2));
}

#[test]
fn the_server_ending_the_session_forgets_it_once() {
    let (mut e, script) = signed_in();
    script.say(Event::SignedOut(SignedOutReason::Expired));
    let update = e.poll(at(1));
    assert_eq!(update.topics, [Topic::Account, Topic::People]);
    assert_eq!(
        update.effects,
        [Effect::ForgetSession, Effect::ForgetAccountState]
    );
    assert_eq!(
        update.notices,
        [Notice::SignedOut(SignedOutReason::Expired)]
    );
    assert_eq!(e.signed_out(), Some(SignedOutReason::Expired));
    assert!(e.account().is_none());
    // The old connection heard it late: already done.
    script.say(Event::SignedOut(SignedOutReason::Revoked));
    quiet(&mut e, at(2));
}

#[test]
fn the_next_wake_is_the_backends_or_the_end_of_slow_down_whichever_is_first() {
    let (mut e, script) = signed_in();
    script.set_wake(Some(at(900)));
    assert_eq!(e.poll(at(0)).next_wake, Some(at(900)));
    write(&mut e, at(0));
    let mut refused = ApiError::new(ErrorCode::RateLimited, "Slow down.");
    refused.retry_after = Some(Duration::from_millis(500));
    script.say(Event::Reply(1, Err(refused.into())));
    assert_eq!(e.poll(at(100)).next_wake, Some(at(600)));
    script.set_wake(None);
    assert_eq!(e.next_wake(), Some(at(600)));
}

#[test]
fn countdowns_round_up() {
    assert_eq!(
        kizuna_client_engine::seconds(Duration::from_millis(4001)),
        5
    );
    assert_eq!(kizuna_client_engine::seconds(Duration::from_secs(4)), 4);
    assert_eq!(kizuna_client_engine::seconds(Duration::ZERO), 0);
}
