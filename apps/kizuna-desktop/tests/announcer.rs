//! The window's one live region (G67), headless: what the session says is heard on every
//! screen, onboarding too (it draws outside the shell): politely as a status, urgently as an
//! alert, the same words twice as two announcements, two in one update both, and gone once
//! `delay-toast` has passed. On the main view, how the connection is stays the status bar's
//! to say.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::TestAppContext;
use kizuna_desktop::onboarding::Step;
use kizuna_session::{Event, Status};
use support::api::{self, Api};
use support::arrival::{connected_window, session_at, step};
use support::{find, poke, snapshot, wait};

/// An API that keeps any username.
fn keeps() -> Api {
    Api::start(|method, path, body| match (method, path) {
        ("POST", "/v1/identity/username") => {
            let name = body
                .split('"')
                .nth(3)
                .map_or_else(String::new, str::to_owned);
            api::kept(&name)
        }
        _ => (404, "{}".to_owned()),
    })
}

#[gpui::test]
fn what_is_said_during_onboarding_is_heard(cx: &mut TestAppContext) {
    let api = keeps();
    let (session, server) = session_at(&api, false, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    assert_eq!(step(&view, cx), Step::Username);
    let announcer = view.read_with(cx, |v, _| v.announcer().clone());
    assert!(announcer.read_with(cx, |a, _| a.saying().is_empty()));

    // Onboarding's own announcement: the username kept.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Status", |l| l == "You're @ada.").is_some(),
        "{}",
        tree.root.outline()
    );

    // Urgent: an alert.
    session.update(cx, |s, cx| s.announce("Couldn't join.", true, cx));
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Alert", |l| l == "Couldn't join.").is_some(),
        "{}",
        tree.root.outline()
    );
    assert!(
        find(&tree, "Status", |l| l == "You're @ada.").is_none(),
        "one announcement at a time"
    );

    // Gone once it has been heard (`delay-toast` later: motion on, as in the app).
    cx.update(|_, cx| kizuna_ui_kit::theme::set_motion_zeroed(false, cx));
    session.update(cx, |s, cx| s.announce("Couldn't join.", true, cx));
    cx.run_until_parked();
    assert!(find(&snapshot(cx), "Alert", |l| l == "Couldn't join.").is_some());
    wait(Duration::from_secs(30), cx);
    let tree = snapshot(cx);
    assert!(find(&tree, "Alert", |l| l == "Couldn't join.").is_none());
    assert!(announcer.read_with(cx, |a, _| a.saying().is_empty()));

    // The same words again are said again.
    for _ in 0..2 {
        session.update(cx, |s, cx| s.announce("Copied.", false, cx));
        cx.run_until_parked();
        assert!(find(&snapshot(cx), "Status", |l| l == "Copied.").is_some());
        wait(Duration::from_secs(30), cx);
        assert!(find(&snapshot(cx), "Status", |l| l == "Copied.").is_none());
    }

    // Two in one update: both heard, each its own node.
    session.update(cx, |s, cx| {
        s.announce("Joined Rust Tokyo.", false, cx);
        s.announce("Couldn't open #design.", true, cx);
    });
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(find(&tree, "Status", |l| l == "Joined Rust Tokyo.").is_some());
    assert!(find(&tree, "Alert", |l| l == "Couldn't open #design.").is_some());
    wait(Duration::from_secs(30), cx);

    // The main view's status bar says the connection went: not said twice.
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    let said = session
        .read_with(cx, |s, _| s.announcement().cloned())
        .unwrap();
    assert!(
        said.connection && said.text.starts_with("You're offline"),
        "{said:?}"
    );
    assert!(announcer.read_with(cx, |a, _| a.saying().is_empty()));
}
