//! Sleep, wake and a new network on the simulation (C5.2), driven only by
//! the wakes the engine hands back: asleep, nothing happens however long
//! and commands wait; awake, it connects at once (not at the next
//! backoff) and quietly; a new network keeps a live connection and
//! retries a waiting one at once.

use kizuna_client_core::backend::{DirectoryReply, Lifecycle, Reply, Simulation};
use kizuna_client_engine::{Outcome, Topic};

use super::*;

const ONE_HOUR: u64 = 3_600_000;

fn life(h: &mut Host, change: Lifecycle) -> Outcome {
    h.handle(Intent::Lifecycle(change))
}

#[test]
fn asleep_nothing_happens_and_commands_wait() {
    let mut h = sample();
    h.wait(300);
    assert!(h.status().is_connected());
    assert_eq!(life(&mut h, Lifecycle::Suspend), Outcome::Done);
    assert_eq!(h.status(), Status::Suspended);
    assert_eq!(h.said(), None, "quiet");
    assert!(!h.was_down());
    let id = h.ask(Intent::CreateWorkspace {
        name: "Later".into(),
        kind: WorkspaceKind::Team,
    });
    assert!(h.is_waiting(id));
    assert_eq!(h.next_wake(), None);

    // No wake at all (`Host::wait` polls at each one): it doesn't spin.
    h.forget();
    h.wait(ONE_HOUR);
    assert!(h.topics.is_empty() && h.notices.is_empty(), "nothing");
    assert_eq!(h.status(), Status::Suspended);

    assert_eq!(life(&mut h, Lifecycle::Resume), Outcome::Done);
    assert_eq!(h.status(), Status::Connecting, "at once");
    h.wait(300);
    assert!(h.status().is_connected());
    assert_eq!(h.said(), None, "a quick return is silent");
    h.wait(20);
    assert!(matches!(
        h.replied(id),
        Some(Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w)))) if w.name == "Later"
    ));
}

/// A server restart: the second try waits until 3.3 s. Woken (or on a new
/// network) at 2.9 s, with the server back, it connects then, before
/// the backoff's time.
#[test]
fn waking_or_a_new_network_reconnects_at_once_not_at_the_next_backoff() {
    for change in [Lifecycle::Resume, Lifecycle::NetworkChanged] {
        let mut h = sample();
        h.wait(300);
        h.handle(Intent::Simulate {
            simulation: Simulation::RestartServer,
        });
        h.wait(2_600);
        let Status::Reconnecting {
            attempt: 2,
            retry_at,
        } = h.status()
        else {
            panic!("the second try: {:?}", h.status())
        };
        assert!(retry_at > h.now() + Duration::from_millis(300));

        assert_eq!(life(&mut h, change), Outcome::Done);
        assert_eq!(h.status(), Status::Connecting, "{change:?}: at once");
        h.wait(300);
        assert!(h.status().is_connected(), "{change:?}");
        assert!(h.now() < retry_at, "{change:?}: before {retry_at:?}");
    }
}

#[test]
fn a_new_network_keeps_a_live_connection() {
    let mut h = sample_connected();
    h.forget();
    assert_eq!(life(&mut h, Lifecycle::NetworkChanged), Outcome::Done);
    assert!(h.status().is_connected());
    assert_eq!(h.heard(Topic::Connection), 0, "not dropped");
}
