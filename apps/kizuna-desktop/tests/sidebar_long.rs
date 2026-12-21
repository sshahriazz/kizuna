//! A long sidebar, headless (G146): "acme" has 1,000 channels. The sidebar lays out only the
//! rows on screen (and the list's overdraw), and builds only those near them, yet every row is
//! reached: End lands on the last row, ↑ on the 1,000th channel (built the frame after), whose
//! menu Shift+F10 opens; the wheel scrolls far from the focused row without losing focus; Home
//! goes back to Inbox, the tree's first item.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{
    Entity, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px,
};
use kizuna_desktop::app_view::AppView;
use kizuna_session::{
    ChannelList, Command, ConversationCommand, ConversationReply, Event, Push, Reply, Session,
    WorkspaceChannels,
};
use support::world::{channel, connected, id, workspace};
use support::{TestServer, find, kit, poke, signed_in, snapshot, stage, window};

/// How many channels "acme" has.
const CHANNELS: usize = 1_000;

/// Channel `i`'s name.
fn name(i: usize) -> String {
    format!("ch-{i:04}")
}

/// A signed-in window on "acme" and its 1,000 channels.
fn long_window(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    let mut acme = workspace("acme");
    acme.default_channel = None;
    server.say(Event::Pushed(Push::WorkspaceCreated(acme)));
    poke(&session, cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchChannels { .. })
            )
        })
        .expect("the shell asked for the channels");
    let channels = (0..CHANNELS)
        .map(|i| channel("acme", &name(i), i32::try_from(i).unwrap()))
        .collect();
    let list = WorkspaceChannels {
        workspace_id: id("acme"),
        categories: Vec::new(),
        channels,
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: false,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::Channels(list))),
    ));
    poke(&session, cx);
    (view, server, session, cx)
}

/// The channel rows in the accessibility tree (those laid out).
fn drawn(cx: &mut VisualTestContext) -> Vec<String> {
    snapshot(cx)
        .root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "TreeItem")
        .filter_map(|(_, n)| n.label.clone())
        .filter(|l| l.starts_with("ch-"))
        .collect()
}

/// The label of what has focus.
fn focused(cx: &mut VisualTestContext) -> String {
    snapshot(cx).focused.unwrap_or_default()
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    // The frame the move asked for (the window follows the scroll).
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn a_long_sidebar_lays_out_the_rows_on_screen_and_reaches_them_all(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = long_window(cx);
    cx.simulate_resize(gpui::size(px(1280.), px(800.)));
    cx.run_until_parked();
    let rows = drawn(cx);
    assert!(
        (10..120).contains(&rows.len()),
        "only the rows on screen and the overdraw: {}",
        rows.len()
    );
    assert_eq!(rows.first().map(String::as_str), Some("ch-0000"));

    // Into the sidebar's rows: its first is the Inbox (the tree's first item).
    let tree = snapshot(cx);
    let inbox = find(&tree, "TreeItem", |l| l.starts_with("Inbox")).expect("Inbox is in the tree");
    assert!(inbox.focusable);
    for _ in 0..12 {
        if focused(cx).contains("Sidebar") {
            break;
        }
        keys("f6", cx);
    }
    // The tree is one Tab stop between the search field and the account strip.
    for _ in 0..6 {
        if focused(cx).contains("Channels ›") {
            break;
        }
        keys("shift-tab", cx);
    }
    keys("home", cx);
    assert!(focused(cx).contains("Inbox"), "{}", focused(cx));

    // End: the last row, Direct messages; ↑ the last channel, built once the list got there.
    keys("end", cx);
    assert!(focused(cx).contains("Direct messages"), "{}", focused(cx));
    keys("up", cx);
    assert!(focused(cx).contains(&name(CHANNELS - 1)), "{}", focused(cx));
    let rows = drawn(cx);
    assert!(rows.len() < 120, "{}", rows.len());
    assert!(rows.contains(&name(CHANNELS - 1)));
    assert!(!rows.contains(&name(0)), "the top isn't laid out any more");

    // Its menu, under it.
    keys("shift-f10", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Menu", |l| l
            == format!("Channel actions: #{}", name(CHANNELS - 1)))
        .is_some(),
        "{}",
        tree.root.outline()
    );
    keys("escape", cx);
    assert!(focused(cx).contains(&name(CHANNELS - 1)), "{}", focused(cx));

    // The wheel far up: focus stays on its row, drawn off screen.
    cx.simulate_event(ScrollEvent {
        position: point(px(160.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(100_000.))),
        modifiers: Modifiers::default(),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let rows = drawn(cx);
    assert!(rows.contains(&name(0)), "scrolled to the top: {rows:?}");
    assert!(
        !rows.contains(&name(CHANNELS - 1)),
        "the focused row is off screen"
    );
    // Focus stayed on it (drawn off screen, outside the tree a screen reader walks): ↑ goes on
    // from it, and the row it lands on comes back into view.
    keys("up", cx);
    assert!(focused(cx).contains(&name(CHANNELS - 2)), "{}", focused(cx));
    assert!(drawn(cx).contains(&name(CHANNELS - 2)));

    // Home: back to the Inbox.
    keys("home", cx);
    assert!(focused(cx).contains("Inbox"), "{}", focused(cx));
    assert!(drawn(cx).contains(&name(0)));
}
