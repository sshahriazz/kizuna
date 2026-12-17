//! The shell, headless (S2): each region redraws only for what it shows (a connection update
//! redraws the status bar alone) and stays in the screen reader's tree when it doesn't, F6
//! and Shift-F6 cycle the regions in a fixed order, the sidebar collapses and comes back
//! (saved in the account's layout) with focus on the open channel, the right panel takes focus
//! as it opens and gives it back as it closes, the status bar says the connection politely,
//! and the live workspace and channels fill the rail, the sidebar and the header.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_session::{Command, Event, IdentityCommand, RenderCounts, Status};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::shell::{ToggleRightPanel, ToggleSidebar};
use support::world::{connected, region, shell, shell_window};
use support::{activate, find, poke, snapshot, tree_now};

fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

#[gpui::test]
fn a_connection_update_redraws_only_the_status_bar(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn: Vec<&str> = counts.since(&before).into_keys().collect();
    assert_eq!(redrawn, ["status-bar"]);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Label", |l| l == "42 ms").is_some(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn screen_readers_keep_every_region_through_a_partial_redraw(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let tree = tree_now(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Navigation", "Workspaces"),
        ("Navigation", "Sidebar"),
        ("Main", "Conversation"),
        ("Heading", "general"),
        ("Label", "42 ms"),
    ] {
        assert!(
            find(&tree, role, |l| l == name).is_some(),
            "{role} {name:?} dropped out:\n{outline}"
        );
    }
}

#[gpui::test]
fn losing_the_connection_redraws_the_banner_never_the_rail_sidebar_or_details(
    cx: &mut TestAppContext,
) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(900.0)));
    cx.dispatch_action(ToggleRightPanel);
    // The panel opens on its spring: let it come to rest.
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        counts.snapshot().contains_key("details"),
        "the right panel is open, drawn"
    );

    let before = counts.snapshot();
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    let redrawn = counts.since(&before);
    assert!(redrawn.contains_key("status-bar"), "{redrawn:?}");
    assert!(redrawn.contains_key("banner"), "{redrawn:?}");
    // The header and the content move down as it grows in: they redraw; the rest stays.
    for quiet in ["rail", "sidebar", "details"] {
        assert!(!redrawn.contains_key(quiet), "{quiet} redrew: {redrawn:?}");
    }
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Reconnect now").is_some(),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn the_live_workspace_and_its_channels_fill_the_regions(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = shell_window(cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Button", |l| l == "acme").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "TreeItem", |l| l.starts_with("general")).is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "TreeItem", |l| l.starts_with("design")).is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "Heading", |l| l == "general").is_some(),
        "{outline}"
    );
    // Not built yet: shown, disabled, saying so.
    assert!(
        find(&tree, "Button", |l| l == "Call").is_some(),
        "{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
}

#[gpui::test]
fn f6_cycles_the_regions_in_order_and_lands_on_the_open_channel(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);

    let mut seen = Vec::new();
    for _ in 0..5 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
        seen.push(region(&shell, cx));
        if region(&shell, cx) == Some("sidebar") {
            let focused = cx.update(|window, cx| focus::focused_name(window, cx));
            assert_eq!(focused.as_deref(), Some("option:general"));
        }
    }
    // The right panel is closed: not a stop. A channel is open: the composer is (S5).
    assert_eq!(
        seen,
        [
            Some("rail"),
            Some("sidebar"),
            Some("main"),
            Some("composer"),
            Some("rail")
        ]
    );
    cx.simulate_keystrokes("shift-f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("composer"));
    // It lands in the field.
    let focused = cx.update(|window, cx| focus::focused_name(window, cx));
    assert_eq!(focused.as_deref(), Some("field:Message #general"));
    cx.simulate_keystrokes("shift-f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("main"));

    // Open, the right panel is a stop (focus goes in as it opens).
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("details"));
    cx.simulate_keystrokes("f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("rail"));
    cx.simulate_keystrokes("shift-f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("details"));
}

#[gpui::test]
fn the_sidebar_collapses_is_saved_and_f6_brings_it_back(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(900.0)));
    cx.run_until_parked();

    cx.dispatch_action(ToggleSidebar);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.sizes().sidebar_collapsed));
    let saved = server.sent(|c| matches!(c, Command::Identity(IdentityCommand::UpdateLayout(_))));
    assert!(saved.is_some(), "the layout went to the server");

    // Still a stop: F6 from the rail expands it, with focus in it.
    cx.simulate_keystrokes("f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("rail"));
    cx.simulate_keystrokes("f6");
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("sidebar"));
    assert_eq!(focused(cx).as_deref(), Some("option:general"));
    assert!(!shell.read_with(cx, |s, _| s.sizes().sidebar_collapsed));
}

#[gpui::test]
fn the_right_panel_takes_focus_as_it_opens_and_gives_it_back_as_it_closes(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(900.0)));
    cx.run_until_parked();
    // From the open channel in the sidebar.
    cx.simulate_keystrokes("f6 f6");
    cx.run_until_parked();
    let before = focused(cx);
    assert_eq!(before.as_deref(), Some("option:general"));

    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("details"));
    assert_eq!(focused(cx).as_deref(), Some("button:Close details"));

    // Its close button closes it; focus is back on the channel.
    activate(cx, "enter");
    assert!(!shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(focused(cx), before);

    // ⌘. from there and back: the same.
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("details"));
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(focused(cx), before);
}

#[gpui::test]
fn the_status_bar_says_the_connection_going_and_coming_back(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    let status = |cx: &mut VisualTestContext, name: &str| {
        let tree = snapshot(cx);
        let found = find(&tree, "Status", |l| l == name).is_some();
        (found, tree.root.outline())
    };
    // A polite live region (`press::live`; the debug tree doesn't show the property): read
    // out when its name changes.
    let (found, outline) = status(cx, "Connected");
    assert!(found, "{outline}");

    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    let (found, outline) = status(cx, "Offline");
    assert!(found, "{outline}");

    server.say(Event::Status(connected(12)));
    poke(&session, cx);
    let (found, outline) = status(cx, "Connected");
    assert!(found, "{outline}");
}

#[gpui::test]
fn choosing_a_place_that_isnt_built_says_it_is_coming(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| {
        nav.open(kizuna_desktop::shell::Place::Discover, cx)
    });
    cx.run_until_parked();
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Heading", |l| l == "Discover communities").is_some(),
        "{}",
        tree.root.outline()
    );
    let says = tree.root.walk().into_iter().any(|(_, node)| {
        node.label
            .as_deref()
            .is_some_and(|l| l.starts_with("Discovering communities is coming soon"))
    });
    assert!(says, "{}", tree.root.outline());
}
