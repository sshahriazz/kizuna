//! The overlay stack in a headless window (moved from v1's Gallery onto a small fixture):
//! placement and flipping, focus in and back to the trigger, Esc closing the topmost only,
//! modals trapping Tab and F6 (and F6 going on from a popover), the layer holding the pointer
//! and the wheel while a list inside still scrolls, toasts over a modal, and focus never lost
//! when the trigger is gone (docs/04 §9.9, §11.2). Motion is zeroed here; `overlay_presence.rs`
//! covers the entrance and exit, `overlay_focus.rs` the rest of focus out.

mod overlay_support;

use gpui::{Bounds, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px};
use kizuna_ui_kit::ActiveTheme as _;
use overlay_support::{Host, activate, bounds, focused, open, open_by_keyboard, press, walk};

fn is_open(host: &gpui::Entity<Host>, cx: &mut gpui::VisualTestContext, which: &str) -> bool {
    host.read_with(cx, |h, _| match which {
        "popover" => h.popover.is_open(),
        "dialog" => h.dialog.is_open(),
        _ => h.toast.is_open(),
    })
}

#[gpui::test]
fn overlays_flip_at_the_window_edges_and_stay_inside(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    cx.simulate_resize(gpui::size(px(600.), px(400.)));
    cx.run_until_parked();
    let (gap, margin) = cx.update(|_, cx| {
        let t = cx.theme();
        (t.space.s1, t.layout.overlay_window_margin)
    });
    let button = |x: f32, y: f32| Bounds::new(point(px(x), px(y)), gpui::size(px(120.), px(32.)));
    let mut open_at = |at: Bounds<gpui::Pixels>| {
        host.update_in(cx, |h, window, cx| {
            h.popover.close(window, cx);
            h.open_at("Popover", at, window, cx);
        });
        cx.run_until_parked();
        bounds(cx, "popover").expect("drawn")
    };

    let below = open_at(button(100., 40.));
    assert_eq!(below.top(), px(72.) + gap, "space-1 below its button");
    assert_eq!(below.left(), px(100.), "left edges aligned");

    let above = open_at(button(100., 340.));
    assert_eq!(
        above.bottom(),
        px(340.) - gap,
        "flipped above at the bottom"
    );

    let right = open_at(button(560., 40.));
    assert!(
        right.right() <= px(600.) - margin + px(0.5),
        "overlay-window-margin inside the right edge: {right:?}"
    );
}

#[gpui::test]
fn every_overlay_opens_and_closes_by_keyboard_and_focus_returns(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);

    // A popover: Enter opens it with focus on its first control; Esc closes it and focus is
    // back on its trigger.
    open_by_keyboard(cx, "Popover");
    assert!(is_open(&host, cx, "popover"));
    assert_eq!(focused(cx), "popover:One", "focus moved in");
    assert_eq!(press(cx, "escape"), "trigger:Popover");
    assert!(!is_open(&host, cx, "popover"));

    // Tab moves inside; past either end it closes, and focus is back on the trigger.
    activate(cx, "enter");
    assert_eq!(press(cx, "tab"), "popover:Pick");
    assert_eq!(
        press(cx, "tab"),
        "trigger:Popover",
        "Tab past the end closes it"
    );
    assert!(!is_open(&host, cx, "popover"));
    activate(cx, "enter");
    assert_eq!(
        press(cx, "shift-tab"),
        "trigger:Popover",
        "and past the start"
    );

    // Only modals trap F6: in a popover it closes it, and the same press goes on to the next
    // pane; Shift-F6 comes back to the trigger, where the page's focus last was.
    activate(cx, "enter");
    assert_eq!(
        press(cx, "f6"),
        "side:Button",
        "closed, and on to the next pane"
    );
    assert!(!is_open(&host, cx, "popover"));
    assert_eq!(press(cx, "shift-f6"), "trigger:Popover");

    // Choosing an item closes it at once; focus is back.
    activate(cx, "enter");
    press(cx, "tab");
    activate(cx, "enter");
    assert!(!is_open(&host, cx, "popover"));
    assert_eq!(focused(cx), "trigger:Popover");
    assert!(bounds(cx, "popover").is_none(), "closed at once, no fade");

    // A dialog: focus inside; Tab and Shift-Tab wrap inside, from a text field too (the
    // editor passes Tab on); F6 stays; Esc closes it.
    assert_eq!(press(cx, "tab"), "trigger:Dialog");
    activate(cx, "enter");
    assert_eq!(focused(cx), "dialog:One");
    assert_eq!(
        walk(cx, "tab", 4),
        ["dialog:Pick", "dialog:Nested", "field:Note", "dialog:One"]
    );
    assert_eq!(press(cx, "shift-tab"), "field:Note", "Shift-Tab wraps");
    assert_eq!(press(cx, "f6"), "field:Note", "F6 stays in a modal");
    assert_eq!(press(cx, "shift-tab"), "dialog:Nested");
    assert_eq!(press(cx, "escape"), "trigger:Dialog");
    assert!(!is_open(&host, cx, "dialog"));
}

#[gpui::test]
fn a_press_outside_closes_a_popover_but_not_an_alert(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    let outside = point(px(900.), px(550.));
    open_by_keyboard(cx, "Popover");
    cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(!is_open(&host, cx, "popover"));
    assert_eq!(focused(cx), "trigger:Popover", "focus back on its trigger");

    host.update_in(cx, |h, window, cx| h.open("Alert", window, cx));
    cx.run_until_parked();
    cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(is_open(&host, cx, "dialog"), "an alert stays");
    assert_eq!(focused(cx), "alert:One", "and keeps focus");
    assert_eq!(
        press(cx, "escape"),
        "trigger:Popover",
        "Esc still closes it"
    );
}

#[gpui::test]
fn esc_closes_only_the_topmost_overlay(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "Dialog");
    walk(cx, "tab", 2);
    assert_eq!(focused(cx), "dialog:Nested");
    activate(cx, "enter");
    assert_eq!(focused(cx), "nested:One", "the nested popover has focus");
    let dialog = bounds(cx, "dialog").expect("the dialog");
    let nested = bounds(cx, "nested").expect("the nested popover");
    assert!(
        nested.top() >= dialog.top(),
        "opened below its trigger in the dialog"
    );

    assert_eq!(press(cx, "escape"), "dialog:Nested", "back to its trigger");
    assert!(is_open(&host, cx, "dialog"), "the dialog under it stays");
    assert!(bounds(cx, "nested").is_none());
    assert_eq!(press(cx, "escape"), "trigger:Dialog");
    assert!(!is_open(&host, cx, "dialog"));
    assert_eq!(
        press(cx, "escape"),
        "trigger:Dialog",
        "nothing left to close"
    );
}

#[gpui::test]
fn focus_is_never_lost_when_the_trigger_is_gone(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "Popover");
    assert_eq!(focused(cx), "popover:One");
    // The trigger's row goes while the popover is open.
    host.update(cx, |h, cx| {
        h.triggers[0].focus = None;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        press(cx, "escape"),
        "host:root",
        "the owner's fallback, not nowhere"
    );
    cx.update(|window, cx| assert!(window.focused(cx).is_some()));
}

fn scroll(cx: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(-200.))),
        ..Default::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn an_open_overlay_holds_the_pointer_and_the_wheel_and_toasts_stay_on_top(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    let offset = |cx: &mut gpui::VisualTestContext| host.read_with(cx, |h, _| h.page.offset());
    let raw = |cx: &mut gpui::VisualTestContext| host.read_with(cx, |h, _| h.raw_scrolls.get());
    let page = bounds(cx, "page").expect("the page");
    let over_page = point(page.center().x, page.bottom() - px(40.));

    // The page scrolls with nothing open, and a raw listener behind it hears the wheel…
    scroll(cx, over_page);
    let scrolled = offset(cx);
    assert!(scrolled.y < px(0.), "the page scrolls: {scrolled:?}");
    assert!(raw(cx) > 0, "the wheel reached the listener behind");

    // …and not while a dialog is open, over it or over the dialog: no wheel event gets past
    // the layer, even to a listener that doesn't check what is hovered.
    host.update_in(cx, |h, window, cx| h.open("Dialog", window, cx));
    cx.run_until_parked();
    let heard = raw(cx);
    let dialog = bounds(cx, "dialog").expect("the dialog");
    for at in [over_page, dialog.center()] {
        scroll(cx, at);
        assert_eq!(offset(cx), scrolled, "the page stays still");
    }
    assert_eq!(raw(cx), heard, "nothing behind the layer heard the wheel");

    // A list inside the dialog still scrolls.
    let list = cx.debug_bounds("dialog-list").expect("the dialog's list");
    scroll(cx, list.center());
    let list_offset = host.read_with(cx, |h, cx| {
        h.dialog.view().map(|v| v.read(cx).list_offset())
    });
    assert!(
        list_offset.is_some_and(|o| o.y < px(0.)),
        "the dialog's list scrolls: {list_offset:?}"
    );
    assert_eq!(offset(cx), scrolled, "and the page still doesn't");
    assert_eq!(raw(cx), heard);

    // Nothing behind it takes a press.
    let behind = host.read_with(cx, |h, _| h.trigger("Behind").bounds.get());
    cx.simulate_click(behind.center(), Modifiers::none());
    assert_eq!(
        host.read_with(cx, |h, _| h.behind),
        0,
        "the page took no press"
    );
    assert!(
        !is_open(&host, cx, "dialog"),
        "a press on the scrim closes a dialog"
    );

    // A toast over the modal: it takes no focus, and its controls still answer.
    host.update_in(cx, |h, window, cx| {
        h.open("Dialog", window, cx);
        h.open("Toast", window, cx);
    });
    cx.run_until_parked();
    assert_eq!(focused(cx), "dialog:One", "toasts never take focus");
    let toast = bounds(cx, "toast").expect("the toast");
    let pick = cx.debug_bounds("toast:Pick").expect("its button");
    assert!(toast.contains(&pick.center()));
    cx.simulate_click(pick.center(), Modifiers::none());
    assert!(!is_open(&host, cx, "toast"), "the toast's button answered");
    assert!(is_open(&host, cx, "dialog"), "the dialog stays");
}
