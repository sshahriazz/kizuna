//! The right panel opened or closed on another device (the account's layout heard from the
//! server; docs/04 §5.1 "Saved", the gap audit's G163): it opens and closes here too, and
//! opening never moves focus, wherever it is: the composer being typed in, Settings, the
//! sidebar.

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{LayoutPatch, LayoutState, PanesPatch};
use kizuna_desktop::shell::Shell;
use kizuna_session::{Event, Push, Session};
use support::motion::{open, quiet};
use support::world::{region, shell};
use support::{TestServer, poke};

/// #general open with real motion.
fn opened(
    cx: &mut TestAppContext,
) -> (
    Entity<Shell>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = open(8, cx);
    let shell = shell(&view, cx);
    (shell, server, session, cx)
}

/// The account's layout with the right panel `open`, as another device saved it.
fn say(open: bool, server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let mut layout = session.read_with(cx, |s, _| s.engine().layout().layout().clone());
    let panes = PanesPatch {
        right_panel_open: Some(open),
        ..PanesPatch::default()
    };
    layout.apply(&LayoutPatch::panes(panes)).unwrap();
    layout.0.version += 1;
    server.say(Event::Pushed(Push::LayoutUpdated(LayoutState(layout.0))));
    poke(session, cx);
    quiet(cx);
}

#[gpui::test]
fn opened_on_another_device_it_opens_here_without_taking_the_composers_focus(
    cx: &mut TestAppContext,
) {
    let (shell, server, session, cx) = opened(cx);
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("composer"));

    let say = |open: bool, cx: &mut VisualTestContext| say(open, &server, &session, cx);
    say(true, cx);
    assert!(
        shell.read_with(cx, |s, _| s.sizes().right_open),
        "it opens here"
    );
    assert_eq!(
        region(&shell, cx),
        Some("composer"),
        "you were typing: focus stays"
    );
    assert!(
        cx.debug_bounds(kizuna_desktop::shell::names::DETAILS)
            .is_some()
    );
    say(false, cx);
    assert!(
        !shell.read_with(cx, |s, _| s.sizes().right_open),
        "it closes here"
    );
    assert!(
        cx.debug_bounds(kizuna_desktop::shell::names::DETAILS)
            .is_none()
    );
    assert_eq!(region(&shell, cx), Some("composer"));
}

#[gpui::test]
fn opened_elsewhere_while_settings_is_open_focus_stays_in_settings(cx: &mut TestAppContext) {
    let (view, server, session, cx) = open(8, cx);
    let shell = shell(&view, cx);
    settings_support::open(&view, cx);
    let before = settings_support::focused(cx);
    assert_eq!(before.as_deref(), Some("option:Profile"));

    say(true, &server, &session, cx);
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open), "it opens");
    assert_eq!(
        settings_support::focused(cx),
        before,
        "focus stays in Settings"
    );
    assert_eq!(region(&shell, cx), Some("sidebar"), "Settings' own nav");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_ne!(
        settings_support::focused(cx),
        before,
        "the keyboard still works there"
    );
}

#[gpui::test]
fn opened_elsewhere_with_focus_in_the_sidebar_focus_stays_there(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = opened(cx);
    for _ in 0..6 {
        if region(&shell, cx) == Some("sidebar") {
            break;
        }
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    assert_eq!(region(&shell, cx), Some("sidebar"));
    let before = settings_support::focused(cx);

    say(true, &server, &session, cx);
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open), "it opens");
    assert_eq!(region(&shell, cx), Some("sidebar"), "not into the panel");
    assert_eq!(settings_support::focused(cx), before);
}
