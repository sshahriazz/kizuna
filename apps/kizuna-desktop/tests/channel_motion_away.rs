//! The channel's motion for rows that aren't drawn (S6; docs/04 §7.3 rows 22, 25, 30, 55; §7.4:
//! nothing catches up), headless, with real motion tokens, on sixty lines:
//!
//! - **A jump to a row never drawn** shows the jumped-to tint as the row first draws.
//! - **Your send while scrolled up** is simply there when you scroll down: its jumbo emoji
//!   doesn't play. The same send at the bottom plays.
//! - **Changes made while a row is scrolled away** (someone else's new reaction, the server's
//!   answer to your send) are as they now stand when it scrolls back: nothing plays.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::ReactionChange;
use kizuna_desktop::app_view::AppView;
use kizuna_feature_messaging::names::JUMPED_ROW;
use kizuna_session::{Event, Push};
use kizuna_ui_kit::emoji::clock;
use support::motion::{answer_send, frame, on_screen, open, quiet, screen, select, total};
use support::poke;
use support::world::{id, shell};

const LINES: u64 = 60;

/// How many emoji play now.
fn playing(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| clock::playing(window, cx))
}

/// The list goes to the row at `position`; at most how many emoji played on the way.
fn scroll(view: &Entity<AppView>, position: usize, cx: &mut VisualTestContext) -> usize {
    let screen = screen(view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    list.update(cx, |l, cx| l.select(position, cx));
    cx.run_until_parked();
    let mut most = playing(cx);
    for _ in 0..60 {
        frame(cx, 16);
        most = most.max(playing(cx));
    }
    quiet(cx);
    most.max(playing(cx))
}

/// You send `words` from the composer.
fn send(view: &Entity<AppView>, words: &str, cx: &mut VisualTestContext) {
    let composer = shell(view, cx).read_with(cx, |s, _| s.composer().clone());
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn a_jump_to_a_row_never_drawn_shows_the_jumped_to_tint(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = open(LINES, cx);
    let shown = on_screen(&view, cx);
    assert!(
        shown.iter().all(|&p| p > 10),
        "the top of the history hasn't drawn: {shown:?}"
    );
    let screen = screen(&view, cx);
    screen.update(cx, |s, cx| s.jump_to(id("m3"), cx));
    cx.run_until_parked();
    let mut tinted = cx.debug_bounds(JUMPED_ROW).is_some();
    for _ in 0..20 {
        frame(cx, 16);
        tinted |= cx.debug_bounds(JUMPED_ROW).is_some();
    }
    assert!(tinted, "the row jumped to shows the tint as it first draws");
    quiet(cx);
    assert!(
        cx.debug_bounds(JUMPED_ROW).is_none(),
        "then it settles back"
    );
}

#[gpui::test]
fn your_send_while_scrolled_up_is_simply_there_when_you_scroll_down(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = open(LINES, cx);
    select(&view, 0, cx);
    send(&view, "🎉", cx);
    quiet(cx);
    let newest = total(&view, cx) - 1;
    assert_eq!(scroll(&view, newest, cx), 0, "nothing catches up");
    assert!(on_screen(&view, cx).contains(&newest), "your send shows");

    // The same send at the bottom: its emoji plays once.
    send(&view, "🎉", cx);
    let mut most = playing(cx);
    for _ in 0..10 {
        frame(cx, 16);
        most = most.max(playing(cx));
    }
    assert_eq!(most, 1, "at the bottom, the jumbo emoji plays");
    quiet(cx);
}

#[gpui::test]
fn changes_made_while_a_row_is_away_play_nothing_when_it_comes_back(cx: &mut TestAppContext) {
    let (view, server, session, cx) = open(LINES, cx);
    send(&view, "Shipping it", cx);
    quiet(cx);
    let newest = total(&view, cx) - 1;
    select(&view, 0, cx);
    assert!(!on_screen(&view, cx).contains(&newest), "scrolled away");

    // Someone else's new chip on the last line, and the server takes your send.
    let change = ReactionChange {
        channel: id("general"),
        message: id(&format!("m{LINES}")),
        emoji: "🎉".into(),
        person: id("mateo"),
        count: 1,
    };
    server.say(Event::Pushed(Push::ReactionAdded(change)));
    poke(&session, cx);
    answer_send(LINES + 1, &server, &session, cx);
    quiet(cx);

    assert_eq!(
        scroll(&view, newest, cx),
        0,
        "nothing plays as they come back"
    );
    assert!(on_screen(&view, cx).contains(&newest));
}
