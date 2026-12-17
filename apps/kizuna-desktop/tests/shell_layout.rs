//! The shell at every window size (docs/04 §5.1), headless: wide docks both panes, medium
//! lays the right panel over the main pane, compact hides the sidebar behind the rail and opens
//! it over the main pane (⌘⇧D, or the open workspace's rail tile); Esc closes what is over it.
//! Each size's accessibility tree has no problems and matches its snapshot
//! (`tests/a11y/shell-<size>.txt`).

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Modifiers, Pixels, TestAppContext, VisualTestContext, px, size};
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::shell::{ToggleRightPanel, ToggleSidebar};
use kizuna_ui_kit::{ActiveTheme as _, focus};
use support::world::{region, shell, shell_window};
use support::{baseline, find, snapshot};

/// The window's width for each size class, from the theme's breakpoints.
fn widths(cx: &mut VisualTestContext) -> [(&'static str, Pixels); 3] {
    let l = cx.update(|_, cx| cx.theme().layout);
    [
        ("compact", l.breakpoint_medium * 0.8),
        ("medium", (l.breakpoint_medium + l.breakpoint_wide) * 0.5),
        ("wide", l.breakpoint_wide * 1.2),
    ]
}

fn resize(cx: &mut VisualTestContext, width: Pixels) {
    cx.simulate_resize(size(width, px(900.0)));
    cx.run_until_parked();
}

fn width(cx: &mut VisualTestContext, selector: &'static str) -> Option<Pixels> {
    cx.debug_bounds(selector).map(|b| b.size.width)
}

fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

/// A click on the open workspace's tile ("acme", the rail's only workspace).
fn press_open_tile(cx: &mut VisualTestContext) {
    let tile = cx.debug_bounds("rail-workspace-0").expect("acme's tile");
    cx.simulate_click(tile.center(), Modifiers::none());
    cx.run_until_parked();
}

/// The open workspace's tile as screen readers hear it: its states.
fn tile_states(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = snapshot(cx);
    find(&tree, "Button", |l| l == "acme")
        .map(|tile| tile.states.clone())
        .unwrap_or_default()
}

#[gpui::test]
fn every_size_has_a_clean_tree_matching_its_snapshot(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = shell_window(cx);
    for (name, w) in widths(cx) {
        resize(cx, w);
        let tree = snapshot(cx);
        assert!(tree.problems().is_empty(), "{name}: {:?}", tree.problems());
        baseline::check(&format!("shell-{name}"), &tree.root.outline());
    }
}

#[gpui::test]
fn wide_docks_both_panes_beside_the_main_pane(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let [_, _, (_, wide)] = widths(cx);
    resize(cx, wide);
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    let right = cx.update(|_, cx| shell.read(cx).sizes().right_open);
    assert!(right);
    assert!(width(cx, "sidebar").is_some_and(|w| w > Pixels::ZERO));
    assert!(width(cx, "details").is_some_and(|w| w > Pixels::ZERO));
    let main = width(cx, "main").unwrap();
    assert!(main > Pixels::ZERO);
}

#[gpui::test]
fn medium_lays_the_right_panel_over_the_main_pane_and_esc_closes_it(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let [_, (_, medium), _] = widths(cx);
    resize(cx, medium);
    let main_before = width(cx, "main").unwrap();
    cx.dispatch_action(ToggleRightPanel);
    cx.run_until_parked();
    assert_eq!(
        width(cx, "main"),
        Some(main_before),
        "the main pane keeps its width"
    );

    cx.dispatch_action(Dismiss);
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| shell.read(cx).sizes().right_open));
    assert_eq!(region(&shell, cx), Some("main"));
}

#[gpui::test]
fn compact_hides_the_sidebar_and_opens_it_over_the_main_pane(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let [(_, compact), _, _] = widths(cx);
    resize(cx, compact);
    let main_before = width(cx, "main").unwrap();

    cx.dispatch_action(ToggleSidebar);
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("sidebar"), "focus goes in");
    assert_eq!(
        focused(cx).as_deref(),
        Some("option:general"),
        "on the open channel"
    );
    assert_eq!(width(cx, "main"), Some(main_before), "over, not beside");
    assert!(!cx.update(|_, cx| shell.read(cx).sizes().sidebar_collapsed));

    cx.dispatch_action(Dismiss);
    cx.run_until_parked();
    assert_eq!(region(&shell, cx), Some("main"));
}

#[gpui::test]
fn in_a_compact_window_the_open_workspaces_tile_shows_and_hides_the_sidebar(
    cx: &mut TestAppContext,
) {
    let (view, _server, _session, cx) = shell_window(cx);
    let shell = shell(&view, cx);
    let [(_, compact), (_, medium), _] = widths(cx);
    resize(cx, compact);
    assert!(width(cx, "sidebar").is_none(), "hidden");
    assert!(tile_states(cx).contains(&"collapsed".to_owned()));

    press_open_tile(cx);
    assert!(width(cx, "sidebar").is_some_and(|w| w > Pixels::ZERO));
    assert_eq!(region(&shell, cx), Some("sidebar"));
    assert_eq!(focused(cx).as_deref(), Some("option:general"));
    assert!(tile_states(cx).contains(&"expanded".to_owned()));

    press_open_tile(cx);
    assert!(tile_states(cx).contains(&"collapsed".to_owned()));
    assert!(!cx.update(|_, cx| shell.read(cx).sizes().sidebar_collapsed));

    // Wider, the sidebar is beside the main pane: the tile only opens its workspace.
    resize(cx, medium);
    let sizes = cx.update(|_, cx| shell.read(cx).sizes());
    press_open_tile(cx);
    assert_eq!(cx.update(|_, cx| shell.read(cx).sizes()), sizes);
    let states = tile_states(cx);
    assert!(
        !states.iter().any(|s| s == "expanded" || s == "collapsed"),
        "{states:?}"
    );
}
