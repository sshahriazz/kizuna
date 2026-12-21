//! A thread's root over its replies (batch 2; docs/04 §9.6; G13, G14, G15, G107), headless: the
//! root leads the replies' list, with v1's "N replies" divider under it, and scrolls with them;
//! ↓ from the root goes into the list and ↑ from its first row comes back; the header counts
//! the replies and Follow thread follows it or stops; a thread known only from a notification
//! fetches its root on its own.

#![allow(clippy::unwrap_used)]

mod message_world;
mod support;
mod threads_world;

use gpui::{Focusable as _, Modifiers, TestAppContext, VisualTestContext};
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{Command, ConversationCommand};
use message_world::open_thread;
use support::world::{id, shell, shell_window};
use support::{find, poke, snapshot};

fn focus_root(replies: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    replies.update_in(cx, |s, window, cx| s.focus_root(window, cx));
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

#[gpui::test]
fn the_root_leads_the_replies_and_scrolls_with_them(cx: &mut TestAppContext) {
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
    assert!(
        find(&tree, "ListItem", |l| l == "2 replies").is_some(),
        "the divider counts the loaded replies:\n{outline}"
    );
    assert!(
        outline.contains("general · 2 replies"),
        "the header counts them too (G14):\n{outline}"
    );

    // Scrolled up past it, the root goes with the replies (one list).
    let before = root.top();
    cx.simulate_event(gpui::ScrollEvent {
        position: divider.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-40.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let root_now = cx.debug_bounds("thread-root").map(|b| b.top());
    let divider_now = cx.debug_bounds("replies-divider").map(|b| b.top());
    if let (Some(root_now), Some(divider_now)) = (root_now, divider_now) {
        assert_eq!(
            divider_now - root_now,
            divider.top() - before,
            "they move together"
        );
    }
}

#[gpui::test]
fn the_arrows_go_from_the_root_into_the_replies_and_back(cx: &mut TestAppContext) {
    let (_view, _server, _session, replies, cx) = open_thread(cx);
    focus_root(&replies, cx);
    let head = replies
        .read_with(cx, |s, _| s.head_position())
        .expect("their start is loaded");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head)),
        "↓: the divider under the root, as v1's next row"
    );
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(
        in_list(&replies, cx),
        (true, Some(head + 1)),
        "the first reply"
    );
    cx.simulate_keystrokes("up up");
    cx.run_until_parked();
    let on_root = cx.update(|window, cx| replies.read(cx).root_focused(window));
    assert!(on_root, "↑ from the divider: the root");
    assert!(!in_list(&replies, cx).0);

    // End from the root: the newest reply.
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let (focused, active) = in_list(&replies, cx);
    let last = replies.read_with(cx, |s, cx| {
        let list = s.list().read(cx);
        list.first_loaded() + list.loaded() - 1
    });
    assert_eq!((focused, active), (true, Some(last)));
}

#[gpui::test]
fn follow_thread_follows_it_or_stops(cx: &mut TestAppContext) {
    // A thread you follow ("plan", from the threads inbox).
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    threads_world::people(&server, &session, cx);
    threads_world::open_plan(&server, &session, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let follow = find(&tree, "Button", |l| l == "Follow thread");
    assert!(follow.is_some(), "the header's toggle:\n{outline}");
    assert!(
        outline.contains("Button \"Follow thread\" · toggled true"),
        "pressed while you follow it:\n{outline}"
    );
    let shell = shell(&view, cx);
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_some()));
    let button = cx.debug_bounds("thread-follow").expect("the toggle");
    cx.simulate_click(button.center(), Modifiers::none());
    poke(&session, cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::SetThreadFollowing {
                    following: false,
                    ..
                })
            )
        })
        .and_then(|asked| server.command(asked));
    assert!(
        matches!(
            asked,
            Some(Command::Conversation(ConversationCommand::SetThreadFollowing { thread, .. }))
                if thread == id("plan")
        ),
        "stops following it: {asked:?}"
    );
}
