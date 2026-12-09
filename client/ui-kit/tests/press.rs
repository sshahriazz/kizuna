//! The press core's behaviour in a headless GPUI window: presses, disabled and busy controls,
//! focus, and what screen readers hear. The fixture (`press_support`) is a component built the
//! way every kit component is (design rule 4).

mod press_support;

use gpui::TestAppContext;
use press_support::{click, focus, focused, key, looks, open, tab};

#[gpui::test]
fn a_press_runs_on_click_and_on_enter_or_space(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "first");
    assert_eq!(*t.clicks.borrow(), ["first"]);
    focus(t.cx, &t.focus[2]);
    key(t.cx, "enter");
    key(t.cx, "space");
    assert_eq!(*t.clicks.borrow(), ["first", "last", "last"]);
}

#[gpui::test]
fn disabled_ignores_the_pointer_and_the_keyboard_and_tab_skips_it(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "locked");
    assert!(
        t.clicks.borrow().is_empty(),
        "a disabled plate ignores clicks"
    );
    assert_eq!(focused(t.cx, &t.focus), None, "and doesn't take focus");
    // Even given focus by hand, Enter and Space do nothing.
    focus(t.cx, &t.focus[1]);
    key(t.cx, "enter");
    key(t.cx, "space");
    assert!(
        t.clicks.borrow().is_empty(),
        "a disabled plate ignores the keyboard"
    );
    focus(t.cx, &t.focus[0]);
    tab(t.cx);
    assert_eq!(focused(t.cx, &t.focus), Some("last"), "Tab steps over it");
    let locked = looks(&t.seen, "locked");
    assert!(locked.hover.is_none() && locked.pressed.is_none() && locked.focus.is_none());
}

#[gpui::test]
fn a_control_disabled_while_focused_keeps_its_place_in_the_tab_order(cx: &mut TestAppContext) {
    let t = open(cx);
    focus(t.cx, &t.focus[2]);
    t.disable_last.set(true);
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    assert_eq!(focused(t.cx, &t.focus), Some("last"), "focus stays on it");
    tab(t.cx);
    assert_eq!(
        focused(t.cx, &t.focus),
        Some("busy"),
        "Tab goes on from where focus was, not from the top"
    );
    // Once focus has left, it is out of the Tab order like any disabled control.
    tab(t.cx);
    tab(t.cx);
    assert_eq!(focused(t.cx, &t.focus), Some("item"));
    tab(t.cx);
    assert_eq!(
        focused(t.cx, &t.focus),
        Some("first"),
        "past the end, round to the top"
    );
    tab(t.cx);
    assert_eq!(
        focused(t.cx, &t.focus),
        Some("busy"),
        "skipping both disabled plates"
    );
}

#[gpui::test]
fn a_menu_item_stays_focusable_while_disabled_and_still_does_nothing(cx: &mut TestAppContext) {
    let t = open(cx);
    focus(t.cx, &t.focus[4]);
    tab(t.cx);
    assert_eq!(
        focused(t.cx, &t.focus),
        Some("item"),
        "reachable though disabled"
    );
    key(t.cx, "enter");
    assert!(t.clicks.borrow().is_empty());
    let item = looks(&t.seen, "item");
    assert!(item.focus.is_none(), "no ring: disabled removes it");
}

#[gpui::test]
fn busy_keeps_focus_and_ignores_presses(cx: &mut TestAppContext) {
    let t = open(cx);
    click(t.cx, "busy");
    focus(t.cx, &t.focus[3]);
    key(t.cx, "enter");
    key(t.cx, "space");
    assert!(
        t.clicks.borrow().is_empty(),
        "presses are ignored while busy"
    );
    focus(t.cx, &t.focus[2]);
    tab(t.cx);
    assert_eq!(focused(t.cx, &t.focus), Some("busy"), "still a Tab stop");
    let busy = looks(&t.seen, "busy");
    assert!(busy.hover.is_some(), "hover still shows");
    assert!(busy.pressed.is_none(), "nothing shows pressed");
}

#[gpui::test]
fn screen_readers_hear_each_state(cx: &mut TestAppContext) {
    let t = open(cx);
    t.cx.simulate_accessibility_activation();
    t.cx.update(|window, _| window.refresh());
    t.cx.run_until_parked();
    let json = t.cx.update(|window, _| window.debug_a11y_tree_json());
    let json = json.unwrap_or_else(|| panic!("an accessibility tree"));
    let tree: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("valid JSON: {e}"));
    let node = |label: &str| {
        tree["nodes"]
            .as_object()
            .and_then(|nodes| nodes.values().find(|n| n["aria"]["label"] == label))
            .map(|n| n["aria"].clone())
            .unwrap_or_else(|| panic!("{label} in {json}"))
    };
    let can = |label: &str, action: &str| {
        node(label)["on_action"]
            .as_array()
            .is_some_and(|actions| actions.iter().any(|a| a == action))
    };
    let mixed = node("mixed");
    assert_eq!(mixed["toggled"], "Mixed");
    assert_eq!(mixed["selected"], true);
    assert_eq!(mixed["role"], "Button");
    let first = node("first");
    assert!(
        first.get("toggled").is_none(),
        "not a toggle: no toggled state"
    );
    assert!(first.get("selected").is_none());
    assert!(can("first", "Click") && can("first", "Focus"));
    assert!(
        !can("locked", "Click") && !can("locked", "Focus"),
        "disabled: listed, but nothing to do"
    );
    assert!(
        can("busy", "Focus") && !can("busy", "Click"),
        "busy: focus kept"
    );
    assert!(
        can("item", "Focus") && !can("item", "Click"),
        "a disabled item: readable"
    );
}
