//! K15's menus and selects in a headless window (docs/04 §9.2 "Select", §9.9 "Menu", §10.3,
//! §11.2): a menu opens by keyboard and by pointer; ↑ ↓ wrap, Home and End jump, a typed
//! letter finds an item; a disabled item is reachable and does nothing; → and ← open and close
//! a submenu; choosing closes every menu and runs the item; Esc closes and focus goes back to
//! the trigger; Tab closes every menu and moves on from the trigger; a menu button is heard
//! collapsed or expanded; a select is heard as "Label: value", opens at its choice, and its
//! new value is heard; under reduce motion a menu closes at once.

mod menu_support;

use std::time::Duration;

use gpui::{Modifiers, TestAppContext, point, px};
use kizuna_ui_kit::a11y;
use menu_support::{Opened, click, drawn, focus, frame, heard, key, on, open};

const MENU: &str = "menu-panel";
const SUBMENU: &str = "submenu-panel";

/// Focuses the "Actions" button and opens its menu with Enter.
fn open_by_keyboard(t: &mut Opened<'_>) {
    let actions = t.bench.read_with(t.cx, |b, _| b.actions.clone());
    focus(t.cx, &actions);
    key(t.cx, "enter");
}

/// Waits out `delay-type-ahead`, so the next letter starts a new search.
fn pause(t: &mut Opened<'_>) {
    t.cx.executor().advance_clock(Duration::from_secs(5));
    t.cx.run_until_parked();
}

fn chosen(t: &Opened<'_>) -> Vec<String> {
    t.chosen.borrow().clone()
}

#[gpui::test]
fn a_menu_opens_by_keyboard_and_its_arrows_wrap_and_jump(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    let button = |t: &mut Opened<'_>| heard(t.cx, "Button", "Actions").expect("the menu button");
    assert!(
        button(&mut t).contains("collapsed"),
        "a menu button is heard collapsed"
    );
    open_by_keyboard(&mut t);
    assert!(drawn(t.cx, MENU), "Enter opens it");
    assert!(
        button(&mut t).contains("expanded"),
        "and expanded while it is open"
    );
    assert_eq!(
        on(t.cx),
        "MenuItem \"Copy\"",
        "opened by keyboard: its first item"
    );
    let walk: Vec<String> = ["down", "down", "down", "down", "up", "end", "home"]
        .into_iter()
        .map(|k| {
            key(t.cx, k);
            on(t.cx)
        })
        .collect();
    assert_eq!(
        walk,
        [
            "MenuItem \"Cut\"",
            "MenuItem \"Notifications\"",
            "MenuItem \"Delete\"",
            "MenuItem \"Copy\"",
            "MenuItem \"Delete\"",
            "MenuItem \"Delete\"",
            "MenuItem \"Copy\"",
        ],
        "a disabled item is reachable; ↓ ↑ wrap; Home and End jump"
    );
    key(t.cx, "escape");
    assert!(!drawn(t.cx, MENU), "Esc closes it");
    assert_eq!(
        on(t.cx),
        "Button \"Actions\"",
        "focus is back on its button"
    );
    assert!(chosen(&t).is_empty());
}

#[gpui::test]
fn type_ahead_finds_an_item_and_a_disabled_one_does_nothing(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    open_by_keyboard(&mut t);
    key(t.cx, "n");
    assert_eq!(on(t.cx), "MenuItem \"Notifications\"");
    pause(&mut t);
    key(t.cx, "d");
    assert_eq!(on(t.cx), "MenuItem \"Delete\"");
    pause(&mut t);
    key(t.cx, "c");
    assert_eq!(on(t.cx), "MenuItem \"Copy\"", "the search wraps");
    key(t.cx, "down");
    assert_eq!(on(t.cx), "MenuItem \"Cut\"");
    key(t.cx, "enter");
    key(t.cx, "space");
    assert!(drawn(t.cx, MENU), "a disabled item keeps the menu open");
    assert!(chosen(&t).is_empty(), "and does nothing");
    key(t.cx, "up");
    key(t.cx, "enter");
    assert_eq!(chosen(&t), ["copy"]);
    assert!(!drawn(t.cx, MENU), "choosing closes the menu");
    assert_eq!(
        on(t.cx),
        "Button \"Actions\"",
        "focus is back on its button"
    );
}

#[gpui::test]
fn a_submenu_opens_with_right_and_closes_with_left_or_escape(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    open_by_keyboard(&mut t);
    key(t.cx, "n");
    assert!(
        heard(t.cx, "MenuItem", "Notifications").is_some_and(|n| n.contains("collapsed")),
        "a submenu row is heard collapsed"
    );
    key(t.cx, "right");
    assert!(drawn(t.cx, SUBMENU), "→ opens it");
    assert_eq!(on(t.cx), "MenuItemRadio \"All\"", "at its first item");
    assert!(
        heard(t.cx, "MenuItem", "Notifications").is_some_and(|n| n.contains("expanded")),
        "and its row is heard expanded"
    );
    assert!(
        heard(t.cx, "MenuItemRadio", "Mentions").is_some_and(|n| n.contains("toggled true")),
        "the chosen level is checked"
    );
    key(t.cx, "left");
    assert!(!drawn(t.cx, SUBMENU), "← closes it");
    assert!(drawn(t.cx, MENU), "and only it");
    assert_eq!(
        on(t.cx),
        "MenuItem \"Notifications\"",
        "focus is back on its row"
    );

    key(t.cx, "enter");
    assert!(drawn(t.cx, SUBMENU), "Enter opens it too");
    key(t.cx, "escape");
    assert!(!drawn(t.cx, SUBMENU), "Esc closes the submenu");
    assert!(drawn(t.cx, MENU), "and leaves its menu open");
    assert_eq!(on(t.cx), "MenuItem \"Notifications\"");

    key(t.cx, "right");
    key(t.cx, "down");
    assert_eq!(on(t.cx), "MenuItemRadio \"Mentions\"");
    key(t.cx, "enter");
    assert_eq!(chosen(&t), ["mentions"]);
    assert!(
        !drawn(t.cx, SUBMENU) && !drawn(t.cx, MENU),
        "choosing in a submenu closes both"
    );
    assert_eq!(
        on(t.cx),
        "Button \"Actions\"",
        "focus is back on the button"
    );
}

#[gpui::test]
fn tab_closes_every_menu_and_moves_on_from_the_trigger(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    open_by_keyboard(&mut t);
    key(t.cx, "tab");
    assert!(!drawn(t.cx, MENU), "Tab closes the menu");
    assert_eq!(
        on(t.cx),
        "ComboBox \"Sort: Newest first\"",
        "and focus moves on from its button"
    );

    open_by_keyboard(&mut t);
    key(t.cx, "shift-tab");
    assert!(!drawn(t.cx, MENU), "Shift-Tab closes it too");
    assert_eq!(
        on(t.cx),
        "Button \"More\"",
        "and focus moves back from its button (wrapping to the last control)"
    );

    open_by_keyboard(&mut t);
    key(t.cx, "n");
    key(t.cx, "right");
    assert!(drawn(t.cx, SUBMENU));
    key(t.cx, "tab");
    assert!(
        !drawn(t.cx, SUBMENU) && !drawn(t.cx, MENU),
        "Tab in a submenu closes every menu"
    );
    assert_eq!(on(t.cx), "ComboBox \"Sort: Newest first\"");

    key(t.cx, "down");
    assert!(drawn(t.cx, MENU), "the select's list is open");
    key(t.cx, "tab");
    assert!(!drawn(t.cx, MENU), "Tab closes a select's list");
    assert_eq!(on(t.cx), "Button \"After\"", "and moves on from the select");

    let more = t.bench.read_with(t.cx, |b, _| b.more.clone());
    focus(t.cx, &more);
    key(t.cx, "enter");
    assert!(drawn(t.cx, MENU));
    key(t.cx, "tab");
    assert!(!drawn(t.cx, MENU));
    assert_eq!(
        on(t.cx),
        "Button \"Actions\"",
        "from the last control's menu, Tab wraps to the first (past the closing menu's row)"
    );
    assert!(chosen(&t).is_empty(), "choosing nothing");
}

#[gpui::test]
fn an_icon_button_that_opens_a_menu_is_heard_collapsed_then_expanded(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    let more = |t: &mut Opened<'_>| heard(t.cx, "Button", "More").expect("the icon button");
    assert!(more(&mut t).contains("collapsed"), "{}", more(&mut t));
    let focus_more = t.bench.read_with(t.cx, |b, _| b.more.clone());
    focus(t.cx, &focus_more);
    key(t.cx, "enter");
    assert!(drawn(t.cx, MENU), "Enter opens its menu");
    assert!(more(&mut t).contains("expanded"), "{}", more(&mut t));
    assert!(
        heard(t.cx, "Button", "Actions").is_some_and(|b| b.contains("collapsed")),
        "the other menu button stays collapsed"
    );
    key(t.cx, "escape");
    assert_eq!(on(t.cx), "Button \"More\"", "focus is back on it");
    assert!(more(&mut t).contains("collapsed"));
}

#[gpui::test]
fn the_pointer_opens_hovers_into_a_submenu_chooses_and_closes(cx: &mut TestAppContext) {
    let t = open(cx, true);
    click(t.cx, "actions");
    assert!(drawn(t.cx, MENU), "a click opens it");
    click(t.cx, "cut");
    assert!(drawn(t.cx, MENU), "a disabled item does nothing");
    click(t.cx, "copy");
    assert_eq!(*t.chosen.borrow(), ["copy"]);
    assert!(!drawn(t.cx, MENU));

    click(t.cx, "actions");
    let row = t.cx.debug_bounds("notifications").expect("drawn").center();
    t.cx.simulate_mouse_move(row, None, Modifiers::none());
    t.cx.run_until_parked();
    assert!(
        drawn(t.cx, SUBMENU),
        "the pointer on a submenu row opens it"
    );
    click(t.cx, "nothing");
    assert_eq!(*t.chosen.borrow(), ["copy", "nothing"]);
    assert!(!drawn(t.cx, SUBMENU) && !drawn(t.cx, MENU));

    click(t.cx, "actions");
    t.cx.simulate_click(point(px(700.), px(500.)), Modifiers::none());
    t.cx.run_until_parked();
    assert!(!drawn(t.cx, MENU), "a press outside closes it");
    assert_eq!(*t.chosen.borrow(), ["copy", "nothing"]);
}

#[gpui::test]
fn nothing_behind_an_open_menu_is_hovered_while_the_pointer_is_on_it(cx: &mut TestAppContext) {
    let t = open(cx, true);
    click(t.cx, "actions");
    let panel = t.cx.debug_bounds(MENU).expect("the menu is drawn");
    let behind = t.cx.debug_bounds("after").expect("the button is drawn");
    // A point on the menu that the button behind it also covers.
    let at = point(
        (panel.left().max(behind.left()) + panel.right().min(behind.right())) / 2.,
        (panel.top().max(behind.top()) + panel.bottom().min(behind.bottom())) / 2.,
    );
    assert!(
        panel.contains(&at) && behind.contains(&at),
        "the menu {panel:?} covers the button {behind:?}"
    );
    t.chosen.borrow_mut().clear();
    for dx in [0., 2., 4.] {
        t.cx.simulate_mouse_move(point(at.x + px(dx), at.y), None, Modifiers::none());
        t.cx.run_until_parked();
    }
    assert!(drawn(t.cx, MENU), "still open");
    assert!(
        !t.chosen.borrow().iter().any(|c| c == "after hovered"),
        "the button behind the menu took the hover: {:?}",
        t.chosen.borrow()
    );
}

#[gpui::test]
fn nothing_behind_a_menu_is_hovered_while_it_enters_or_after(cx: &mut TestAppContext) {
    let t = open(cx, false);
    click(t.cx, "actions");
    frame(t.cx, 16);
    let panel = t.cx.debug_bounds(MENU).expect("the menu is drawn");
    let behind = t.cx.debug_bounds("after").expect("the button is drawn");
    let at = point(
        (panel.left().max(behind.left()) + panel.right().min(behind.right())) / 2.,
        (panel.top().max(behind.top()) + panel.bottom().min(behind.bottom())) / 2.,
    );
    t.chosen.borrow_mut().clear();
    for step in 0u8..30 {
        t.cx.simulate_mouse_move(
            point(at.x + px(f32::from(step % 3)), at.y),
            None,
            Modifiers::none(),
        );
        frame(t.cx, 16);
    }
    assert!(drawn(t.cx, MENU), "still open");
    assert!(
        !t.chosen.borrow().iter().any(|c| c == "after hovered"),
        "the button behind the menu took the hover: {:?}",
        t.chosen.borrow()
    );
}

#[gpui::test]
fn a_select_is_heard_with_its_value_and_chosen_by_keyboard(cx: &mut TestAppContext) {
    let mut t = open(cx, true);
    let combo = heard(t.cx, "ComboBox", "Sort: Newest first").expect("named Label: value");
    assert!(
        combo.contains("collapsed") && combo.contains("focusable"),
        "{combo}"
    );
    let sort = t.bench.read_with(t.cx, |b, _| b.sort.clone());
    focus(t.cx, &sort);
    key(t.cx, "down");
    assert!(drawn(t.cx, MENU), "↓ opens its list");
    assert_eq!(on(t.cx), "ListBox \"Sort\"", "focus is in the list");
    assert!(
        heard(t.cx, "ListBoxOption", "Newest first").is_some_and(|n| n.contains("selected")),
        "the chosen option is heard selected"
    );
    assert!(
        heard(t.cx, "ComboBox", "Sort: Newest first").is_some_and(|n| n.contains("expanded")),
        "and the select expanded"
    );
    key(t.cx, "down");
    key(t.cx, "enter");
    assert_eq!(chosen(&t), ["sort 1"]);
    assert!(!drawn(t.cx, MENU), "choosing closes the list");
    assert_eq!(
        on(t.cx),
        "ComboBox \"Sort: Oldest first\"",
        "focus is back, and the new value is heard"
    );

    key(t.cx, "end");
    assert!(drawn(t.cx, MENU), "End opens it at the last option");
    key(t.cx, "enter");
    assert!(drawn(t.cx, MENU), "a disabled option can't be chosen");
    key(t.cx, "escape");
    assert!(!drawn(t.cx, MENU), "Esc closes it");
    assert_eq!(on(t.cx), "ComboBox \"Sort: Oldest first\"");
    assert_eq!(chosen(&t), ["sort 1"], "nothing changed");

    pause(&mut t);
    key(t.cx, "m");
    assert!(drawn(t.cx, MENU), "a typed letter opens it");
    key(t.cx, "enter");
    assert_eq!(
        chosen(&t),
        ["sort 1", "sort 2"],
        "at the next option starting with it"
    );
}

#[gpui::test]
fn a_select_opens_and_chooses_by_pointer(cx: &mut TestAppContext) {
    let t = open(cx, true);
    click(t.cx, "sort");
    assert!(drawn(t.cx, MENU), "a click opens its list");
    let list = t.cx.debug_bounds(MENU).expect("drawn");
    let trigger = t.cx.debug_bounds("sort").expect("drawn");
    assert!(
        list.size.width >= trigger.size.width && list.top() >= trigger.bottom(),
        "under the select, at least as wide: {list:?} {trigger:?}"
    );
    click(t.cx, "menu-options-option-3");
    assert!(drawn(t.cx, MENU), "a disabled option does nothing");
    click(t.cx, "menu-options-option-2");
    assert_eq!(*t.chosen.borrow(), ["sort 2"]);
    assert!(!drawn(t.cx, MENU));
    assert!(heard(t.cx, "ComboBox", "Sort: Most replies").is_some());
}

#[gpui::test]
fn a_menu_fades_out_on_escape_closes_at_once_when_chosen_and_under_reduce_motion(
    cx: &mut TestAppContext,
) {
    let mut t = open(cx, false);
    open_by_keyboard(&mut t);
    frame(t.cx, 1000);
    key(t.cx, "escape");
    frame(t.cx, 16);
    assert!(drawn(t.cx, MENU), "Esc fades it out");
    frame(t.cx, 1000);
    assert!(!drawn(t.cx, MENU), "then it is gone");

    open_by_keyboard(&mut t);
    frame(t.cx, 1000);
    key(t.cx, "enter");
    frame(t.cx, 16);
    assert!(!drawn(t.cx, MENU), "choosing closes it at once");
    assert_eq!(chosen(&t), ["copy"]);

    t.cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    open_by_keyboard(&mut t);
    frame(t.cx, 1000);
    assert!(drawn(t.cx, MENU));
    key(t.cx, "escape");
    frame(t.cx, 16);
    assert!(
        !drawn(t.cx, MENU),
        "under reduce motion Esc closes it at once"
    );
    assert_eq!(on(t.cx), "Button \"Actions\"");
}
