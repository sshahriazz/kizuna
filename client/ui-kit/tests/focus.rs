//! Keyboard focus in a headless GPUI window (moved from v1's Gallery onto a small fixture):
//! the Tab order, roving lists and type-ahead, F6 panes (a collapsed one included), modals,
//! and every action reached without a pointer (docs/04 §11.2).

mod focus_support;

use std::time::Duration;

use focus_support::{
    CONTENT, HEADER, INDEX, SECTIONS, activate, focused, labels, open, press, region, walk,
};
use gpui::TestAppContext;
use kizuna_ui_kit::ActiveTheme as _;

#[gpui::test]
fn tab_walks_the_exact_focus_order_and_wraps(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    let forward = [
        "radio:System",
        "section:Colours",
        "button:Press",
        // The disabled button (Locked) is skipped.
        "button:Play",
        "button:Open dialog",
        "radio:System",
    ];
    assert_eq!(walk(cx, "tab", forward.len()), forward);
    // Shift-Tab walks the same stops backwards: no keyboard trap anywhere.
    let mut backward = forward[..forward.len() - 1].to_vec();
    backward.reverse();
    assert_eq!(walk(cx, "shift-tab", backward.len()), backward);
}

#[gpui::test]
fn arrows_home_end_and_type_ahead_move_inside_lists(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let mode = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| desk.read(cx).mode);

    // A radio group: arrows move *and* select, both ways, wrapping.
    assert_eq!(press(cx, "tab"), "radio:System");
    assert_eq!(press(cx, "right"), "radio:Light");
    assert_eq!(press(cx, "right"), "radio:Dark");
    assert_eq!(mode(cx), 2, "moving selects");
    assert_eq!(press(cx, "right"), "radio:System", "radio groups wrap");
    assert_eq!(press(cx, "left"), "radio:Dark");
    assert_eq!(press(cx, "home"), "radio:System");
    assert_eq!(press(cx, "end"), "radio:Dark");
    assert_eq!(
        press(cx, "down"),
        "radio:System",
        "↓ moves in a radio group too"
    );
    assert_eq!(press(cx, "down"), "radio:Light");
    assert_eq!(mode(cx), 1);

    // A list that stops at the ends, with type-ahead.
    assert_eq!(press(cx, "tab"), "section:Colours");
    assert_eq!(press(cx, "up"), "section:Colours", "lists don't wrap");
    assert_eq!(walk(cx, "down", 2), ["section:Contrast", "section:Type"]);
    assert_eq!(press(cx, "right"), "section:Type", "→ isn't for a column");
    assert_eq!(press(cx, "end"), "section:Text and boxes");
    assert_eq!(press(cx, "m"), "section:Motion", "type-ahead");
    assert_eq!(press(cx, "home"), "section:Colours");
    assert_eq!(press(cx, "c"), "section:Contrast", "the same letter cycles");
    activate(cx, "enter");
    assert_eq!(cx.update(|_, cx| desk.read(cx).opened), Some(1));
    assert_eq!(focused(cx), "section:Contrast", "focus stays");

    // Tab leaves the list (one Tab stop); Shift-Tab comes back to the same item.
    assert_eq!(press(cx, "tab"), "button:Press");
    assert_eq!(press(cx, "shift-tab"), "section:Contrast");
    // The radio group's Tab stop is the chosen option.
    assert_eq!(press(cx, "shift-tab"), "radio:Light");
}

#[gpui::test]
fn type_ahead_waits_on_the_executor_clock(cx: &mut TestAppContext) {
    let (_desk, cx) = open(cx);
    assert_eq!(walk(cx, "tab", 2)[1], "section:Colours");
    assert_eq!(press(cx, "t"), "section:Type");
    assert_eq!(press(cx, "e"), "section:Text and boxes", "te…");
    assert_eq!(
        press(cx, "t"),
        "section:Text and boxes",
        "\"tet\" matches nothing"
    );
    let pause = cx.update(|_, cx| cx.theme().motion.delay.type_ahead);
    cx.executor()
        .advance_clock(pause + Duration::from_millis(1));
    assert_eq!(
        press(cx, "t"),
        "section:Type",
        "after a pause, a new search"
    );
}

#[gpui::test]
fn f6_cycles_panes_and_remembers_where_focus_was(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    assert_eq!(press(cx, "f6"), "radio:System");
    assert_eq!(region(&desk, cx), Some(HEADER));
    assert_eq!(press(cx, "f6"), "section:Colours", "the pane's entry");
    assert_eq!(region(&desk, cx), Some(INDEX));
    assert_eq!(press(cx, "down"), "section:Contrast");
    assert_eq!(press(cx, "f6"), "button:Press", "the first control");
    assert_eq!(press(cx, "tab"), "button:Play");
    assert_eq!(press(cx, "f6"), "radio:System", "wraps to the header");
    assert_eq!(press(cx, "f6"), "section:Contrast", "back where it was");
    assert_eq!(press(cx, "f6"), "button:Play", "back where it was");
    assert_eq!(press(cx, "shift-f6"), "section:Contrast");
    assert_eq!(region(&desk, cx), Some(INDEX));
}

#[gpui::test]
fn a_collapsed_pane_is_still_reached_with_f6(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    press(cx, "f6");
    press(cx, "f6");
    assert_eq!(press(cx, "down"), "section:Contrast");
    press(cx, "f6");
    assert_eq!(press(cx, "tab"), "button:Play");
    assert_eq!(press(cx, "shift-f6"), "section:Contrast");

    // A narrow window: the index collapses with focus in it. Focus moves to the main pane,
    // never to nowhere (§11.2, *Lost focus*).
    desk.update(cx, |d, cx| d.set_compact(true, cx));
    cx.run_until_parked();
    assert_eq!(focused(cx), "button:Play");
    assert_eq!(region(&desk, cx), Some(CONTENT));

    // F6 still lands in the collapsed index, which shows itself (§5.1).
    assert_eq!(press(cx, "shift-f6"), "section:Contrast");
    assert!(cx.update(|_, cx| desk.read(cx).index_shown));
    assert_eq!(region(&desk, cx), Some(INDEX));
    // Esc closes it, and focus goes back to the main pane.
    assert_eq!(press(cx, "escape"), "button:Play");
    assert!(!cx.update(|_, cx| desk.read(cx).index_shown));
    assert_eq!(press(cx, "f6"), "radio:System");
    assert_eq!(press(cx, "f6"), "section:Contrast", "shown again");

    // A pane that isn't part of this layout at all is skipped.
    desk.update(cx, |d, cx| {
        d.regions.set_revealable(INDEX, false);
        d.index_shown = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "button:Play");
    assert_eq!(
        press(cx, "shift-f6"),
        "radio:System",
        "the index is skipped"
    );
    assert_eq!(press(cx, "f6"), "button:Play", "the index is skipped");
}

#[gpui::test]
fn focus_taken_away_stays_in_its_pane_when_the_pane_is_still_there(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    press(cx, "f6");
    press(cx, "f6");
    assert_eq!(press(cx, "end"), "section:Text and boxes");
    // The row with focus goes away (its list changed: another workspace's), the pane stays:
    // focus lands in the pane, on the list's current item (its first: the one that had focus
    // went), never on nothing.
    desk.update(cx, |d, cx| {
        d.sections_shown = 3;
        d.sections.set_labels(labels(&SECTIONS[..3]), cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(region(&desk, cx), Some(INDEX));
    assert_eq!(focused(cx), "section:Colours");
}

#[gpui::test]
fn a_modal_traps_tab_and_f6_and_gives_focus_back(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let is_open = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| desk.read(cx).dialog.open);
    assert_eq!(walk(cx, "tab", 5)[4], "button:Open dialog");
    activate(cx, "enter");
    assert!(is_open(cx));
    assert_eq!(focused(cx), "dialog:OK", "focus moves in");
    // Tab and Shift-Tab wrap inside it; F6 stays.
    assert_eq!(press(cx, "tab"), "dialog:Cancel");
    assert_eq!(press(cx, "tab"), "dialog:OK");
    assert_eq!(press(cx, "shift-tab"), "dialog:Cancel");
    assert_eq!(press(cx, "shift-tab"), "dialog:OK");
    assert_eq!(press(cx, "f6"), "dialog:OK");
    assert_eq!(press(cx, "shift-f6"), "dialog:OK");
    // Esc closes it and focus goes back to its trigger.
    assert_eq!(press(cx, "escape"), "button:Open dialog");
    assert!(!is_open(cx));
    // So does a button inside it, by keyboard.
    activate(cx, "space");
    assert_eq!(press(cx, "tab"), "dialog:Cancel");
    activate(cx, "enter");
    assert!(!is_open(cx));
    assert_eq!(focused(cx), "button:Open dialog");
    // Outside a modal, Tab leaves again.
    assert_eq!(press(cx, "tab"), "radio:System");
}

#[gpui::test]
fn every_action_is_reachable_without_a_pointer(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    // The mode: Tab to the group, arrow to Dark.
    press(cx, "tab");
    press(cx, "right");
    press(cx, "right");
    // The index: End, then Enter on the item.
    assert_eq!(press(cx, "tab"), "section:Colours");
    press(cx, "end");
    activate(cx, "enter");
    // The buttons: Enter or Space.
    assert_eq!(press(cx, "tab"), "button:Press");
    activate(cx, "enter");
    activate(cx, "space");
    assert_eq!(press(cx, "tab"), "button:Play");
    activate(cx, "enter");
    // The dialog: opens, and Esc closes it back onto its button.
    assert_eq!(press(cx, "tab"), "button:Open dialog");
    activate(cx, "enter");
    assert!(cx.update(|_, cx| desk.read(cx).dialog.open));
    assert_eq!(press(cx, "escape"), "button:Open dialog");
    // Back to the index: type to jump, Enter to open.
    assert_eq!(walk(cx, "shift-tab", 3)[2], "section:Text and boxes");
    assert_eq!(press(cx, "m"), "section:Motion");
    activate(cx, "enter");

    cx.update(|_, cx| {
        let d = desk.read(cx);
        assert_eq!(d.mode, 2);
        assert_eq!(d.presses, 2);
        assert_eq!(d.plays, 1);
        assert_eq!(d.opened, Some(3));
        assert!(!d.dialog.open);
    });
}
