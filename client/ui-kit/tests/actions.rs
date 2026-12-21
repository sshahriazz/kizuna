//! K12's components in a headless window (docs/04 §9.1, §10, §11): buttons, icon buttons and
//! links press on a click, Enter and Space, and never while disabled or loading; Tab skips a
//! disabled button and keeps a loading one; a floating toolbar is one Tab stop with the arrows
//! inside; keyboard focus rings a bordered button's edge and a click doesn't, unless rings are
//! always shown (then a click rings it too, under the pointer and after); Underline links
//! underlines a link standing alone at rest, and running-text links always are; a loading
//! button's spinner waits for `delay-pending`, under reduce motion too; and what a screen
//! reader hears from each.

mod actions_support;

use actions_support::{STOPS, click, edge, focus, focused, key, open, underlines};
use gpui::TestAppContext;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y::{self, Node, Snapshot};

fn tab(t: &mut actions_support::Opened<'_>) {
    t.cx.update(|window, cx| window.focus_next(cx));
    t.cx.run_until_parked();
}

#[gpui::test]
fn presses_land_on_click_enter_and_space(cx: &mut TestAppContext) {
    let t = open(cx, false);
    click(t.cx, "save");
    click(t.cx, "close");
    click(t.cx, "guide");
    assert_eq!(*t.clicks.borrow(), ["save", "close", "guide"]);
    t.clicks.borrow_mut().clear();
    for (i, name) in [(0, "save"), (4, "close"), (5, "guide")] {
        focus(t.cx, &t.focus[i]);
        key(t.cx, "enter");
        key(t.cx, "space");
        assert_eq!(
            t.clicks.borrow().len(),
            2,
            "{name}: Enter and Space each press"
        );
        t.clicks.borrow_mut().clear();
    }
}

#[gpui::test]
fn disabled_and_loading_buttons_never_press(cx: &mut TestAppContext) {
    let t = open(cx, true);
    click(t.cx, "off");
    click(t.cx, "busy");
    for i in [1, 2] {
        focus(t.cx, &t.focus[i]);
        key(t.cx, "enter");
        key(t.cx, "space");
    }
    assert!(t.clicks.borrow().is_empty(), "{:?}", t.clicks.borrow());
}

#[gpui::test]
fn tab_skips_a_disabled_button_and_keeps_a_loading_one(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    focus(t.cx, &t.focus[0].clone());
    tab(&mut t);
    assert_eq!(
        focused(&mut t),
        Some("busy"),
        "over the disabled one, onto the busy one"
    );
    tab(&mut t);
    assert_eq!(focused(&mut t), Some("members"));
}

#[gpui::test]
fn a_toggle_button_flips_and_is_heard_as_pressed(cx: &mut TestAppContext) {
    let t = open(cx, false);
    let pressed = |tree: &Snapshot| {
        find(tree, "Button", "Members").map(|n| n.states.contains(&"toggled true".to_owned()))
    };
    assert_eq!(pressed(&snapshot(t.cx)), Some(true));
    click(t.cx, "members");
    assert!(!t.members.get());
    assert_eq!(pressed(&snapshot(t.cx)), Some(false));
}

#[gpui::test]
fn a_floating_toolbar_is_one_tab_stop_with_the_arrows_inside(cx: &mut TestAppContext) {
    let mut t = open(cx, false);
    focus(t.cx, &t.focus[5].clone());
    tab(&mut t);
    let on = |t: &mut actions_support::Opened<'_>| {
        let tree = snapshot(t.cx);
        tree.root
            .walk()
            .into_iter()
            .map(|(_, n)| n)
            .find(|n| n.focused)
            .and_then(|n| n.label.clone())
    };
    assert_eq!(
        on(&mut t).as_deref(),
        Some("Edit"),
        "Tab lands on the first tool"
    );
    key(t.cx, "right");
    assert_eq!(on(&mut t).as_deref(), Some("Copy"));
    key(t.cx, "end");
    assert_eq!(
        on(&mut t).as_deref(),
        Some("Delete"),
        "a disabled tool is still reachable"
    );
    key(t.cx, "enter");
    assert!(t.clicks.borrow().is_empty(), "and does nothing");
    key(t.cx, "home");
    key(t.cx, "enter");
    assert_eq!(*t.clicks.borrow(), ["edit"]);
    tab(&mut t);
    assert_eq!(
        focused(&mut t),
        Some(STOPS[0]),
        "Tab leaves the toolbar at once"
    );
}

#[gpui::test]
fn keyboard_focus_rings_the_edge_and_a_click_does_not(cx: &mut TestAppContext) {
    let t = open(cx, false);
    let (ring, strong) = t.cx.update(|_, cx| {
        let c = &cx.theme().colors;
        (c.focus_ring, c.border_strong)
    });
    assert_eq!(edge(t.cx, "save"), Some(strong), "at rest: border-strong");
    focus(t.cx, &t.focus[0]);
    key(t.cx, "a");
    assert_eq!(
        edge(t.cx, "save"),
        Some(ring),
        "keyboard focus: the edge turns focus-ring"
    );
    click(t.cx, "save");
    assert_eq!(edge(t.cx, "save"), Some(strong), "a click shows no ring");
}

#[gpui::test]
fn with_rings_always_shown_a_click_rings_the_edge_too(cx: &mut TestAppContext) {
    let t = open(cx, false);
    let (ring, strong) = t.cx.update(|_, cx| {
        let c = &cx.theme().colors;
        (c.focus_ring, c.border_strong)
    });
    t.cx.update(|_, cx| a11y::set_focus_rings(true, cx));
    assert_eq!(edge(t.cx, "save"), Some(strong), "not focused: no ring");
    click(t.cx, "save");
    assert_eq!(
        edge(t.cx, "save"),
        Some(ring),
        "a click rings it, the pointer still on it"
    );
    t.cx.simulate_mouse_move(
        gpui::point(gpui::px(600.), gpui::px(620.)),
        None,
        gpui::Modifiers::none(),
    );
    t.cx.run_until_parked();
    assert_eq!(
        edge(t.cx, "save"),
        Some(ring),
        "and once the pointer leaves"
    );
    t.cx.update(|_, cx| a11y::set_focus_rings(false, cx));
    assert_eq!(
        edge(t.cx, "save"),
        Some(strong),
        "turned off: the pointer's focus shows none, at once"
    );
    key(t.cx, "a");
    assert_eq!(edge(t.cx, "save"), Some(ring), "the keyboard's still does");
}

#[gpui::test]
fn underline_links_underlines_a_link_standing_alone_at_rest(cx: &mut TestAppContext) {
    let t = open(cx, false);
    assert_eq!(underlines(t.cx, "guide"), 1, "running text: always");
    assert_eq!(underlines(t.cx, "profile"), 0, "alone: not at rest");
    t.cx.update(|_, cx| a11y::set_underline_links(true, cx));
    assert_eq!(
        underlines(t.cx, "profile"),
        1,
        "Underline links: at rest too"
    );
    assert_eq!(underlines(t.cx, "guide"), 1);
    t.cx.update(|_, cx| a11y::set_underline_links(false, cx));
    assert_eq!(underlines(t.cx, "profile"), 0, "off again at once");
}

#[gpui::test]
fn a_loading_buttons_spinner_waits_for_delay_pending(cx: &mut TestAppContext) {
    let t = open(cx, false);
    let delay = t.cx.update(|_, cx| cx.theme().motion.delay.pending);
    assert!(!delay.is_zero(), "motion is not zeroed here");
    t.busy.set(true);
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    assert!(
        t.cx.debug_bounds("busy-spinner").is_none(),
        "no spinner yet"
    );
    t.cx.executor().advance_clock(delay / 2);
    t.cx.run_until_parked();
    assert!(
        t.cx.debug_bounds("busy-spinner").is_none(),
        "a quick action never flashes it"
    );
    t.cx.executor().advance_clock(delay);
    t.cx.run_until_parked();
    assert!(
        t.cx.debug_bounds("busy-spinner").is_some(),
        "after delay-pending it shows"
    );
    t.busy.set(false);
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    assert!(
        t.cx.debug_bounds("busy-spinner").is_none(),
        "done: gone at once"
    );
}

#[gpui::test]
fn under_reduce_motion_the_spinner_waits_the_same_and_still_shows(cx: &mut TestAppContext) {
    let t = open(cx, false);
    t.cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    let delay = t.cx.update(|_, cx| cx.theme().motion.delay.pending);
    t.busy.set(true);
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    assert!(t.cx.debug_bounds("busy-spinner").is_none());
    t.cx.executor().advance_clock(delay);
    t.cx.run_until_parked();
    assert!(
        t.cx.debug_bounds("busy-spinner").is_some(),
        "waiting is still shown, standing still"
    );
}

fn snapshot(cx: &mut gpui::VisualTestContext) -> Snapshot {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    Snapshot::parse(&json).expect("a tree")
}

fn find<'a>(tree: &'a Snapshot, role: &str, label: &str) -> Option<&'a Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, node)| node)
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
}

#[gpui::test]
fn screen_readers_hear_each_by_role_name_and_state(cx: &mut TestAppContext) {
    let t = open(cx, true);
    let tree = snapshot(t.cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let node = |role: &str, label: &str| {
        find(&tree, role, label).unwrap_or_else(|| panic!("{role} \"{label}\" is in the tree"))
    };
    assert!(node("Button", "Save").focusable);
    assert!(
        !node("Button", "Delete channel").focusable,
        "disabled: listed, not a Tab stop"
    );
    assert!(
        node("Button", "Send invite").focusable,
        "loading: still a Tab stop"
    );
    assert!(node("Link", "Read the guide").focusable);
    let keys = &node("Button", "Keyboard shortcuts").states;
    assert!(
        keys.iter()
            .any(|s| s.starts_with("keys ") && s.contains('/')),
        "its shortcut is heard: {keys:?}"
    );
    let bar = node("Toolbar", "Format");
    let tools: Vec<&str> = bar
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "Button")
        .filter_map(|(_, n)| n.label.as_deref())
        .collect();
    assert_eq!(tools, ["Edit", "Copy", "Delete"]);
}
