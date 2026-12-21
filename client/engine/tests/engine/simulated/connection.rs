//! The connection on the simulation: connecting at start, offline and
//! back, a server restart, "Slow down", an old build; and a command sent
//! while connecting waits, goes out on connecting, and its reply arrives,
//! driven only by the wakes the engine hands back.

use kizuna_client_core::backend::{DirectoryReply, Network, Reply, Simulation};
use kizuna_client_engine::{Notice, Outcome, Topic, UpdateRequired, seconds};
use kizuna_client_store::{Delivery, NOT_SENT};

use super::*;

/// The banner screens show over what was saved, as `kizuna-session`'s
/// `screen_state` reads the engine (`None`: the content, no banner).
fn banner(h: &Host) -> Option<&'static str> {
    match h.status() {
        Status::Offline | Status::Failed => Some("offline"),
        Status::Reconnecting { .. } => Some("reconnecting"),
        Status::Connecting | Status::Suspended if h.was_down() => Some("reconnecting"),
        Status::Connecting | Status::Suspended | Status::Connected { .. } => None,
    }
}

fn simulate(h: &mut Host, simulation: Simulation) -> Outcome {
    h.handle(Intent::Simulate { simulation })
}

/// It connects by itself; screens show content throughout (what was saved
/// while connecting), and nothing is announced at start.
#[test]
fn it_connects_at_start() {
    let mut h = sample();
    assert_eq!(h.status(), Status::Connecting);
    assert_eq!(banner(&h), None);
    h.wait(300);
    assert!(h.status().is_connected());
    assert_eq!(banner(&h), None);
    assert_eq!(h.said(), None);
}

/// Offline: screens show the offline banner, screen readers hear it,
/// commands wait (each one's dialog can say so); back online, they go out
/// and that is announced too.
#[test]
fn offline_and_back() {
    let mut h = sample();
    h.wait(300);
    simulate(&mut h, Simulation::Network(Network::Offline));
    assert_eq!(banner(&h), Some("offline"));
    assert!(h.said().unwrap().starts_with("You're offline."));

    let id = h.ask(Intent::CreateWorkspace {
        name: "Later".into(),
        kind: WorkspaceKind::Team,
    });
    assert_eq!((h.waiting(), h.is_waiting(id)), (1, true));

    simulate(&mut h, Simulation::Network(Network::Normal));
    assert_eq!(
        banner(&h),
        Some("reconnecting"),
        "connecting again after being down"
    );
    h.forget();
    h.wait(300);
    assert_eq!(banner(&h), None);
    // A workspace being made isn't a message.
    assert_eq!(h.said(), Some("Connected again."));
    assert!(!h.is_waiting(id), "went out");
    h.wait(12);
    assert!(matches!(
        h.replied(id),
        Some(Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w)))) if w.name == "Later"
    ));
    assert_eq!(h.unanswered(), 0);
}

/// A server restart: reconnecting (announced once), backing off, then back.
#[test]
fn a_server_restart() {
    let mut h = sample();
    h.wait(300);
    simulate(&mut h, Simulation::RestartServer);
    assert_eq!(banner(&h), Some("reconnecting"));
    assert_eq!(
        h.said(),
        Some("Lost the connection to the server. Reconnecting…")
    );
    let said = h.all_said().len();
    h.wait(1000);
    assert!(
        matches!(h.status(), Status::Reconnecting { attempt: 2, .. }),
        "the second try: {:?}",
        h.status()
    );
    assert_eq!(h.all_said().len(), said, "said once, not per attempt");
    h.wait(2000);
    assert!(h.status().is_connected());
    assert_eq!(h.said(), Some("Connected again."));
    assert_eq!(banner(&h), None);
}

/// Refused for going too fast: screen readers hear "Slow down" once (not
/// that the message failed), the countdown runs until sends may go again,
/// the refused message stays on its way and goes again by itself once
/// it ends, and one written meanwhile waits behind it instead of being
/// refused too (the retry policy, C17).
#[test]
fn going_too_fast_says_slow_down_counts_down_and_sends_after() {
    let mut h = sample_connected();
    let (team, general, _) = team_with_channels(&mut h);
    assert_eq!(simulate(&mut h, Simulation::RateLimit), Outcome::Done);
    let Outcome::Posted(first) = send(&mut h, team, general, "hi") else {
        panic!("posted")
    };
    h.forget();
    h.wait(20);
    assert!(
        !h.notices.iter().any(|n| matches!(n, Notice::Replied(..))),
        "not answered yet: it goes again"
    );
    assert_eq!(
        h.messages().outgoing_message(first).map(|o| &o.delivery),
        Some(&Delivery::Sending)
    );
    assert_eq!(h.heard(Topic::SlowDown), 1, "the countdown starts");
    assert_eq!(
        h.said(),
        Some("Slow down. You can send again in 5 seconds.")
    );
    let left = |h: &Host| h.slow_down(h.now());
    assert_eq!(left(&h).map(seconds), Some(5));

    // Written while slowed: it waits, so nothing more is refused or said.
    let Outcome::Posted(second) = send(&mut h, team, general, "hi again") else {
        panic!("posted")
    };
    h.wait(20);
    assert_eq!(h.all_said().len(), 1);
    assert_eq!(h.heard(Topic::SlowDown), 1);

    h.wait(2000);
    assert_eq!(left(&h).map(seconds), Some(3));
    h.wait(3000);
    assert!(h.heard(Topic::SlowDown) >= 2, "and it ends");
    // When it ended the first went again and was taken; then the second,
    // which the allowance (refilled by one only) may refuse once more,
    // with a short wait of its own and no word.
    assert!(
        left(&h).is_none_or(|l| l < Duration::from_secs(1)),
        "{:?}",
        left(&h)
    );
    h.wait(1000);
    assert_eq!(left(&h), None);
    assert_eq!(h.all_said().len(), 1, "\"Slow down\" said once");
    // Sent in the order written, nothing failed.
    assert!(h.messages().outgoing(general).next().is_none());
    let sent: Vec<_> = h
        .notices
        .iter()
        .filter_map(|n| match n {
            Notice::Sent { local, .. } => Some(*local),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [first, second], "in the order written");
    assert!(
        !h.all_said().iter().any(|(text, _)| text == NOT_SENT),
        "never said it failed"
    );
}

/// A build too old for the server: said once, with what to show, and the
/// person stays signed in.
#[test]
fn update_required_leaves_the_person_signed_in() {
    let (mut h, wire) = signed_in_live();
    h.forget();
    wire.inject([Event::UpdateRequired {
        min_client_version: "0.3.0".into(),
        release_url: "https://example.invalid/kizuna/0.3.0".into(),
    }]);
    h.poll();
    let updates: Vec<&Notice> = h
        .notices
        .iter()
        .filter(|n| matches!(n, Notice::UpdateRequired(_)))
        .collect();
    assert_eq!(
        updates,
        [&Notice::UpdateRequired(UpdateRequired {
            min_client_version: "0.3.0".into(),
            release_url: "https://example.invalid/kizuna/0.3.0".into(),
        })]
    );
    assert!(h.account().is_some());
    assert!(
        !h.notices.iter().any(|n| matches!(n, Notice::SignedOut(_))),
        "an update notice doesn't sign out"
    );
}

#[test]
fn a_command_sent_while_connecting_is_answered_once_connected() {
    let mut e = Engine::new(Box::new(MockBackend::new(Moment::ZERO)), Mode::Sample);
    assert_eq!(e.status(), Status::Connecting);
    let Outcome::Sent(asked) = e.handle(
        Intent::FetchInvites {
            workspace: Id::from_u128(7),
        },
        Moment::ZERO,
    ) else {
        panic!("sent")
    };
    let update = e.poll(Moment::ZERO);
    assert_eq!(update.topics, [Topic::Outbox]);
    assert_eq!(e.waiting(), 1, "waits for the connection");

    // Follow the wakes, as a host's timer would.
    let mut now = Moment::ZERO;
    let mut seen = Vec::new();
    let mut replied = None;
    for _ in 0..10 {
        let Some(wake) = e.next_wake() else { break };
        assert!(wake >= now, "wakes never go back");
        now = wake;
        let update = e.poll(now);
        seen.extend(update.topics);
        for notice in update.notices {
            if let Notice::Replied(id, result) = notice {
                replied = Some((id, result));
            }
        }
        if replied.is_some() {
            break;
        }
    }
    let none = Reply::Directory(DirectoryReply::Invites(Vec::new()));
    assert_eq!(replied, Some((asked, Ok(none))));
    assert!(e.status().is_connected());
    assert!(seen.contains(&Topic::Connection) && seen.contains(&Topic::Outbox));
    assert!(
        seen.iter()
            .all(|t| matches!(t, Topic::Connection | Topic::Outbox)),
        "a list of invites changes nothing else: {seen:?}"
    );
    assert_eq!((e.waiting(), e.unanswered()), (0, 0));
}
