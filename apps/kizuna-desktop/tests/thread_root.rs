//! A thread's root over its replies (batch 2; docs/04 §9.6; G13, G14, G15), headless: once their
//! start is loaded the root is the replies' first row, v1's "N replies" divider under it (one
//! list item, heard as the root and its count), scrolling with them; the list's own keys reach
//! it (↑, Home, Page Up), and focus stays in the list wherever it scrolls. With no reply listed
//! the root stands on its own: the arrows on it stay, and once a reply comes its focus moves
//! into the list, onto it.

#![allow(clippy::unwrap_used)]

mod message_world;
mod support;

use gpui::{Focusable as _, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::Body;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{ChatMessage, Event, MessageKind, Push};
use message_world::{ada, open_thread, open_thread_with};
use support::world::id;
use support::{NOW_MS, find, poke, snapshot};

fn focus_root(replies: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    replies.update_in(cx, |s, window, cx| s.focus_root(window, cx));
    cx.run_until_parked();
}

fn focus_list(replies: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let list = replies.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.run_until_parked();
}

/// Whether the replies' list holds keyboard focus, and its active row.
fn in_list(
    replies: &gpui::Entity<ChannelScreen>,
    cx: &mut VisualTestContext,
) -> (bool, Option<usize>) {
    cx.update(|window, cx| {
        let list = replies.read(cx).list();
        let focused = list.focus_handle(cx).is_focused(window);
        (focused, list.read(cx).active())
    })
}

fn head(replies: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) -> usize {
    replies
        .read_with(cx, |s, _| s.head_position())
        .expect("their start is loaded")
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

#[gpui::test]
fn the_root_is_the_replies_first_row_and_scrolls_with_them(cx: &mut TestAppContext) {
    let (_view, _server, _session, _replies, cx) = open_thread(cx);
    let root = cx.debug_bounds("thread-root").expect("the root");
    let divider = cx
        .debug_bounds("replies-divider")
        .expect("v1's divider under it");
    assert!(
        root.bottom() <= divider.top(),
        "the root over the divider: {root:?} {divider:?}"
    );
    assert!(
        cx.debug_bounds("thread-root-scroll").is_none(),
        "in the list, not a pane of its own above it"
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let item = find(&tree, "ListItem", |l| {
        l.contains("The new tokens are in.") && l.ends_with(", 2 replies")
    })
    .unwrap_or_else(|| panic!("heard as the root and the loaded replies' count:\n{outline}"));
    assert!(
        item.walk()
            .iter()
            .any(|(_, n)| n.label.as_deref() == Some("2 replies")),
        "one list item, the divider inside it:\n{}",
        item.outline()
    );
    assert!(
        find(&tree, "Group", |l| l.contains("The new tokens are in.")).is_none(),
        "no group of its own inside the list:\n{outline}"
    );
    assert!(
        outline.contains("general · 2 replies"),
        "the header counts them too (G14):\n{outline}"
    );

    // Scrolled, the root goes with the replies (one list).
    cx.simulate_event(gpui::ScrollEvent {
        position: divider.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-40.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let root_now = cx
        .debug_bounds("thread-root")
        .expect("the root, still drawn");
    let divider_now = cx
        .debug_bounds("replies-divider")
        .expect("the divider, still drawn");
    assert_eq!(
        divider_now.top() - root_now.top(),
        divider.top() - root.top(),
        "they move together"
    );
}

#[gpui::test]
fn the_lists_keys_reach_the_root_as_v1s_first_row(cx: &mut TestAppContext) {
    let (_view, _server, _session, replies, cx) = open_thread(cx);
    let head = head(&replies, cx);
    focus_list(&replies, cx);
    keys("home", cx);
    assert_eq!(in_list(&replies, cx), (true, Some(head)), "Home: the root");
    keys("down", cx);
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head + 1)),
        "↓: the first reply"
    );
    keys("up", cx);
    assert_eq!(in_list(&replies, cx), (true, Some(head)), "↑: the root");
    keys("end", cx);
    let (_, newest) = in_list(&replies, cx);
    assert!(newest > Some(head + 1), "End: the newest reply");
    keys("pageup", cx);
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head)),
        "Page Up: the root, v1's row 1 of N"
    );
}

#[gpui::test]
fn the_root_scrolled_out_of_view_keeps_the_lists_focus(cx: &mut TestAppContext) {
    let (_view, _server, _session, replies, cx) = open_thread_with(40, cx);
    cx.simulate_resize(size(px(1400.0), px(600.0)));
    cx.run_until_parked();
    let head = head(&replies, cx);
    focus_list(&replies, cx);
    keys("home", cx);
    assert_eq!(in_list(&replies, cx), (true, Some(head)));
    assert!(cx.debug_bounds("thread-root").is_some(), "shown at Home");

    // The wheel takes the root out of the drawn rows.
    let over = cx
        .debug_bounds("replies-divider")
        .expect("the divider")
        .center();
    for _ in 0..30 {
        cx.simulate_event(gpui::ScrollEvent {
            position: over,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-400.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        if cx.debug_bounds("thread-root").is_none() {
            break;
        }
    }
    assert!(
        cx.debug_bounds("thread-root").is_none(),
        "scrolled out of the drawn rows"
    );
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head)),
        "focus stays in the list, on the root"
    );
    keys("down", cx);
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head + 1)),
        "the keys go on from it"
    );
}

#[gpui::test]
fn the_root_on_its_own_stays_on_the_arrows_then_joins_the_list(cx: &mut TestAppContext) {
    let (_view, server, session, replies, cx) = open_thread_with(0, cx);
    assert!(
        cx.debug_bounds("thread-root").is_some(),
        "no reply yet: the root on its own, at the top"
    );
    focus_root(&replies, cx);
    let on_root =
        |cx: &mut VisualTestContext| cx.update(|window, cx| replies.read(cx).root_focused(window));
    for key in ["down", "pagedown", "end", "up", "pageup", "home"] {
        keys(key, cx);
        assert!(on_root(cx), "{key}: nothing under it, focus stays");
    }

    // A reply comes: the root is the list's first row, and the focus goes with it.
    let reply = ChatMessage::new(
        id("thread"),
        id("r1"),
        1,
        ada(),
        MessageKind::Text(Body::plain("On it.")),
        NOW_MS,
    );
    server.say(Event::Pushed(Push::MessagePosted(Box::new(reply), None)));
    poke(&session, cx);
    let head = head(&replies, cx);
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head)),
        "focus moved into the list, onto the root"
    );
}
