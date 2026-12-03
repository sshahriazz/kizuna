use std::time::Duration;

use gpui::TestAppContext;
use kizuna_client_core::backend::Command;
use kizuna_ui_kit::screen::{self, ScreenState};

use super::*;

fn start(cx: &mut TestAppContext) -> Entity<Session> {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        init_mock(cx)
    })
}

fn wait(cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn said(session: &Entity<Session>, cx: &mut TestAppContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

fn post() -> Command {
    Command::Post {
        conversation: "design".into(),
        text: "hi".into(),
    }
}

/// It connects by itself; screens show content throughout (what was saved
/// while connecting), and nothing is announced at start.
#[gpui::test]
fn it_connects_at_start(cx: &mut TestAppContext) {
    let session = start(cx);
    assert_eq!(session.read_with(cx, |s, _| s.status()), Status::Connecting);
    wait(cx, 300);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Populated);
    assert_eq!(said(&session, cx), None);
}

/// Offline: screens show the offline banner, screen readers hear it, posts
/// wait; back online, they go out and that is announced too.
#[gpui::test]
fn offline_and_back(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx)
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Offline);
    assert!(said(&session, cx).unwrap().starts_with("You're offline."));

    let id = session.update(cx, |s, cx| s.send(post(), cx));
    assert_eq!(session.read_with(cx, |s, _| s.waiting()), 1);

    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Normal), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| screen::state(cx)),
        ScreenState::Reconnecting,
        "connecting again after being down"
    );
    let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let heard = replies.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&session, move |_, e: &SessionEvent, _| {
            heard.borrow_mut().push(e.clone())
        })
    });
    wait(cx, 300);
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Populated);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Connected again. Sending 1 waiting message.")
    );
    wait(cx, 12);
    assert!(
        replies
            .borrow()
            .contains(&SessionEvent::Reply(id, Ok(Reply::Posted { seq: 1001 })))
    );
    assert_eq!(session.read_with(cx, |s, _| s.unanswered()), 0);
}

/// A server restart: reconnecting (announced once), backing off, then back.
#[gpui::test]
fn a_server_restart(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    session.update(cx, |s, cx| s.simulate(Simulation::RestartServer, cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Reconnecting);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Lost the connection to the server. Reconnecting…")
    );
    wait(cx, 1000);
    let status = session.read_with(cx, |s, _| s.status());
    assert_eq!(status_label(status), "Reconnecting (try 2)…");
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Lost the connection to the server. Reconnecting…"),
        "said once, not per attempt"
    );
    wait(cx, 2000);
    assert!(session.read_with(cx, |s, _| s.status().is_connected()));
    assert_eq!(said(&session, cx).as_deref(), Some("Connected again."));
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Populated);
}

/// Developer → Screen state wins over the connection until "Follow the
/// connection".
#[gpui::test]
fn a_forced_state_wins_until_released(cx: &mut TestAppContext) {
    let session = start(cx);
    wait(cx, 300);
    cx.update(|cx| screen::set_state(ScreenState::Empty, cx));
    session.update(cx, |s, cx| {
        s.simulate(Simulation::Network(Network::Offline), cx)
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Empty);
    cx.update(screen::follow_connection);
    assert_eq!(cx.update(|cx| screen::state(cx)), ScreenState::Offline);
}

/// The same words can be said twice (a second failure).
#[gpui::test]
fn announcements_count(cx: &mut TestAppContext) {
    let session = start(cx);
    session.update(cx, |s, cx| s.announce("Couldn't send.", true, cx));
    session.update(cx, |s, cx| s.announce("Couldn't send.", true, cx));
    let a = session
        .read_with(cx, |s, _| s.announcement().cloned())
        .unwrap();
    assert_eq!((a.serial, a.urgent), (2, true));
}
