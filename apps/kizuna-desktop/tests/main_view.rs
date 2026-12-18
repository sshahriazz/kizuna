//! The main view, headless, with a change the server refused (a preference's, C17):
//! a `SlowDown` counts down from when the answer arrived, redrawing each second by itself (the
//! alert says the wait once, the ticking seconds aren't read out), and offers Retry only once
//! the wait is over; a `SignIn` offers "Sign in", which takes the person
//! to signing in; signing out (or the server ending the session) forgets the refused change.
//! The note under the headline is read out as it appears.

#![allow(clippy::unwrap_used)] // helpers outside #[test] functions too

mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::main_view::MainView;
use kizuna_desktop::onboarding::Step;
use kizuna_feature_settings::appearance::{self, Change};
use kizuna_session::{
    ApiError, BackendError, Command, ErrorCode, Event, IdentityCommand, SignedOutReason, Status,
};
use kizuna_ui_kit::a11y::Snapshot;
use support::{TestServer, find, poke, signed_in, snapshot, stage, wait, window};

/// A signed-in window on its main view, the preferences' sync working.
fn main_window(cx: &mut TestAppContext) -> (Entity<AppView>, TestServer, &mut VisualTestContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    cx.update(|cx| appearance::install(None, cx));
    let (view, cx) = window(&session, cx);
    server.say(Event::Status(Status::Connected {
        rtt: Duration::ZERO,
    }));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    (view, server, cx)
}

/// "Dark" (Settings → Appearance) goes to the server, which refuses it with `code` (`wait`:
/// how long it asks to wait first).
fn refuse_a_change(
    view: &Entity<AppView>,
    server: &TestServer,
    code: ErrorCode,
    wait: Option<Duration>,
    cx: &mut VisualTestContext,
) {
    cx.update(|_, cx| appearance::change(Change::Mode(kizuna_ui_kit::theme::Mode::Dark), cx));
    cx.run_until_parked();
    let sent = server
        .sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdatePreferences(_))))
        .expect("the change went to the server");
    let mut error = ApiError::new(code, "Couldn't save your appearance.");
    error.retry_after = wait;
    server.say(Event::Reply(sent, Err(BackendError::Api(error))));
    assert_eq!(stage(view, cx), "main");
    let session = cx.update(|_, cx| kizuna_session::session(cx)).unwrap();
    poke(&session, cx);
}

/// The tree as the last frame drew it: nothing redrawn to read it.
fn as_drawn(cx: &mut VisualTestContext) -> Snapshot {
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    Snapshot::parse(&json).unwrap()
}

fn says(tree: &Snapshot, words: &str) -> bool {
    find(tree, "Alert", |l| l.contains(words)).is_some()
}

/// The countdown beside the alert (a label, not read out as it ticks).
fn counts(tree: &Snapshot, words: &str) -> bool {
    find(tree, "Label", |l| l == words).is_some()
}

#[gpui::test]
fn a_slow_down_counts_down_then_offers_retry(cx: &mut TestAppContext) {
    let (view, server, cx) = main_window(cx);
    // The server's wait is longer than the engine holds a change for: it answers at once.
    refuse_a_change(
        &view,
        &server,
        ErrorCode::RateLimited,
        Some(Duration::from_secs(40)),
        cx,
    );
    let tree = snapshot(cx);
    let waiting = "Couldn't save your appearance. Wait 40 s before trying again.";
    assert!(says(&tree, waiting), "{}", tree.root.outline());
    assert!(counts(&tree, "You can try again in 40 s."));
    assert!(
        find(&tree, "Button", |l| l == "Try again").is_none(),
        "no Retry yet"
    );

    // A second on, the view redrew by itself: the countdown ticked, the alert didn't (it
    // would be read out every second).
    wait(Duration::from_secs(1), cx);
    let tree = as_drawn(cx);
    assert!(
        counts(&tree, "You can try again in 39 s."),
        "{}",
        tree.root.outline()
    );
    assert!(says(&tree, waiting));
    assert!(!says(&tree, "39 s"));
    assert!(find(&tree, "Button", |l| l == "Try again").is_none());

    // Once the wait is over: the alert says so (read out once more), and Retry.
    wait(Duration::from_secs(39), cx);
    let tree = as_drawn(cx);
    assert!(says(
        &tree,
        "Couldn't save your appearance. You can try again now."
    ));
    assert!(find(&tree, "Label", |l| l.starts_with("You can try again in")).is_none());
    assert!(
        find(&tree, "Button", |l| l == "Try again").is_some(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn a_change_the_server_took_no_session_for_offers_sign_in(cx: &mut TestAppContext) {
    let (view, server, cx) = main_window(cx);
    refuse_a_change(&view, &server, ErrorCode::Unauthenticated, None, cx);
    let tree = snapshot(cx);
    assert!(says(&tree, "Couldn't save your appearance."));
    assert!(find(&tree, "Button", |l| l == "Try again").is_none());
    assert!(
        find(&tree, "Button", |l| l == "Sign in").is_some(),
        "{}",
        tree.root.outline()
    );

    // Keys reach it with Tab (past the shell's regions); it takes the person to signing in.
    for _ in 0..40 {
        let tree = snapshot(cx);
        if find(&tree, "Button", |l| l == "Sign in").is_some_and(|n| n.focused) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    support::activate(cx, "enter");
    assert_eq!(stage(&view, cx), "onboarding");
    let step = view.read_with(cx, |v, cx| match v.stage() {
        Stage::Onboarding(o) => o.read(cx).step(),
        _ => unreachable!(),
    });
    assert_eq!(step, Step::SignIn);
    assert!(
        cx.update(|_, cx| appearance::refused(cx)).is_none(),
        "theirs: forgotten"
    );
}

#[gpui::test]
fn the_session_ending_forgets_a_refused_change(cx: &mut TestAppContext) {
    let (view, server, cx) = main_window(cx);
    // Not allowed: answered at once, never tried again by itself.
    refuse_a_change(&view, &server, ErrorCode::Forbidden, None, cx);
    assert!(cx.update(|_, cx| appearance::refused(cx)).is_some());

    server.say(Event::SignedOut(SignedOutReason::Revoked));
    let session = cx.update(|_, cx| kizuna_session::session(cx)).unwrap();
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "onboarding");
    assert!(
        cx.update(|_, cx| appearance::refused(cx)).is_none(),
        "the next person doesn't see it"
    );
}

#[gpui::test]
fn the_note_under_the_headline_is_read_out(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, _server) = signed_in(cx);
    let note = "This device couldn't keep you signed in, so you'll sign in again next time.";
    let (_view, cx) =
        cx.add_window_view(|window, cx| MainView::new(session, Some(note.into()), window, cx));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Status", |l| l == note).is_some(),
        "{}",
        tree.root.outline()
    );
}
