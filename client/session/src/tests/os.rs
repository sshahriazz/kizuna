//! Following the OS (C5.2): what the sleep and wake observers call reaches
//! the engine (asleep: quiet, no timer; awake: connecting at once), and a
//! new route is a network change for the connection. GPUI's test platform
//! never sleeps, so the observers themselves are only registered here;
//! the engine's behaviour is `client/engine/tests/engine/lifecycle.rs`'s.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicU8, Ordering};

use kizuna_client_host_native::network::{PROBE_EVERY, Route};

use super::*;

/// The mock, with the lifecycle changes it was handed.
struct Recording {
    mock: MockBackend,
    seen: Shared<Lifecycle>,
}

impl Backend for Recording {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        self.mock.send(command, now)
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.mock.resend(id, command, now);
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        self.mock.poll(now)
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.mock.status()
    }

    fn lifecycle(&mut self, change: Lifecycle, now: Moment) {
        self.seen.borrow_mut().push(change);
        self.mock.lifecycle(change, now);
    }
}

fn status(session: &Entity<Session>, cx: &mut TestAppContext) -> Status {
    session.read_with(cx, |s, _| s.status())
}

#[gpui::test]
fn asleep_is_quiet_and_untimed_and_waking_connects_at_once(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    assert!(session.update(cx, |s, cx| s.lifecycle(Lifecycle::Suspend, cx)));
    assert_eq!(status(&session, cx), Status::Suspended);
    assert_eq!(shown(&session, cx), ScreenState::Populated);
    assert_eq!(said(&session, cx), None);
    assert!(
        session.read_with(cx, |s, _| s.driver.is_none()),
        "no timer while asleep"
    );
    wait(cx, 3_600_000);
    assert_eq!(status(&session, cx), Status::Suspended);
    assert!(
        !session.update(cx, |s, cx| s.lifecycle(Lifecycle::Suspend, cx)),
        "asleep already"
    );

    assert!(session.update(cx, |s, cx| s.lifecycle(Lifecycle::Resume, cx)));
    assert_eq!(status(&session, cx), Status::Connecting, "at once");
    wait(cx, 300);
    assert!(status(&session, cx).is_connected());
    assert_eq!(said(&session, cx), None, "a quick return is silent");
}

/// Following the OS is once; the simulation looks at no route.
#[gpui::test]
fn following_the_os_is_once(cx: &mut TestAppContext) {
    let session = start(cx);
    assert!(!session.read_with(cx, |s, _| s.follows_os()));
    session.update(cx, |s, cx| s.follow_os(cx));
    session.update(cx, |s, cx| s.follow_os(cx));
    assert!(session.read_with(cx, |s, _| s.follows_os()));
    assert!(
        !session.read_with(cx, |s, _| s.watches_network()),
        "no network to lose"
    );
    wait(cx, 300);
    assert!(status(&session, cx).is_connected());
}

/// The last byte of the address the fake route leaves from.
static ADDRESS: AtomicU8 = AtomicU8::new(20);

fn fake_route() -> Route {
    Route {
        v4: Some(IpAddr::V4(Ipv4Addr::new(
            192,
            168,
            1,
            ADDRESS.load(Ordering::Relaxed),
        ))),
        v6: None,
    }
}

/// Live, the route is looked at every few seconds: where it starts is no
/// change; a new one is, once.
#[gpui::test]
fn a_new_route_is_a_network_change(cx: &mut TestAppContext) {
    let seen = Shared::default();
    let backend = Recording {
        mock: MockBackend::connected(),
        seen: seen.clone(),
    };
    let session = live_on(Box::new(backend), Some(ada()), Host::default(), cx);
    session.update(cx, |s, cx| s.follow(fake_route, cx));
    assert!(session.read_with(cx, |s, _| s.watches_network()));
    let every = u64::try_from(PROBE_EVERY.as_millis()).unwrap();
    wait(cx, every * 3);
    assert!(seen.borrow().is_empty(), "where it starts");

    ADDRESS.store(31, Ordering::Relaxed);
    wait(cx, every);
    assert_eq!(*seen.borrow(), [Lifecycle::NetworkChanged]);
    wait(cx, every * 3);
    assert_eq!(seen.borrow().len(), 1, "once");
}
