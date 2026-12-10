//! Tooltips in a headless window (docs/04 §9.9 *Tooltip*, §7.3 row 11): keyboard focus shows
//! one at once and the pointer after `delay-tooltip`; a neighbour's swaps in at once within
//! `delay-tooltip-swap`, leaving one tooltip, not two; Esc hides it without moving focus; a
//! press on its control hides it and it stays hidden while the pointer stays; and it is not an
//! accessibility node (its control carries its name and keys).

mod panels_support;

use gpui::TestAppContext;
use kizuna_ui_kit::ActiveTheme as _;
use panels_support::{
    a11y, bounds, frame, hover, hover_nothing, ms, open, overlap_across, press, settle, tooltip,
};

#[gpui::test]
fn keyboard_focus_shows_a_tooltip_at_once_and_esc_hides_it(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, false);
    assert_eq!(press(cx, "tab"), "host:members");
    let members = bounds(cx, "members").expect("drawn");
    let shown = tooltip(cx).expect("shown at once with keyboard focus");
    assert!(
        shown.top() >= members.bottom() && overlap_across(shown, members),
        "under its control: {shown:?} for {members:?}"
    );

    // Esc hides it, and only it: focus stays on the control.
    assert_eq!(press(cx, "escape"), "host:members", "focus stays");
    settle(cx);
    assert!(tooltip(cx).is_none(), "Esc hid it");

    // Focus moves on: the neighbour's shows at once, under the neighbour.
    assert_eq!(press(cx, "tab"), "host:pin");
    let pin = bounds(cx, "pin").expect("drawn");
    let next = tooltip(cx).expect("the neighbour's, at once");
    assert!(overlap_across(next, pin), "{next:?} under {pin:?}");

    // Back to the first: its tooltip comes back (Esc held it only until focus left).
    assert_eq!(press(cx, "shift-tab"), "host:members");
    settle(cx);
    let back = tooltip(cx).expect("shown again");
    assert!(overlap_across(back, members));
}

#[gpui::test]
fn the_pointer_shows_a_tooltip_after_its_delay_and_a_neighbour_swaps_in_at_once(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open(cx, false);
    let (delay, swap) = cx.update(|_, cx| {
        let d = &cx.theme().motion.delay;
        (d.tooltip, d.tooltip_swap)
    });
    assert!(!delay.is_zero() && !swap.is_zero(), "the tokens give both");

    hover(cx, "members");
    frame(cx, ms(delay) / 2);
    assert!(tooltip(cx).is_none(), "not before its delay");
    frame(cx, ms(delay));
    let members = bounds(cx, "members").expect("drawn");
    let first = tooltip(cx).expect("after its delay");
    assert!(overlap_across(first, members));
    settle(cx);

    // Onto the neighbour: its tooltip at once, and the first gone at once (one, not two).
    hover(cx, "pin");
    let pin = bounds(cx, "pin").expect("drawn");
    let swapped = tooltip(cx).expect("swapped in at once");
    let from = |b: gpui::Bounds<gpui::Pixels>, c: gpui::Bounds<gpui::Pixels>| {
        (b.center().x - c.center().x).abs()
    };
    assert!(
        from(swapped, pin) < from(swapped, members),
        "the neighbour's: {swapped:?}"
    );

    // Off both, and back after the swap delay has passed: the full delay again.
    hover_nothing(cx);
    settle(cx);
    assert!(tooltip(cx).is_none(), "hidden once the pointer left");
    frame(cx, ms(swap) + ms(delay));
    hover(cx, "members");
    assert!(tooltip(cx).is_none(), "the swap delay has passed: it waits");
    frame(cx, ms(delay));
    assert!(tooltip(cx).is_some());
}

#[gpui::test]
fn a_press_hides_the_tooltip_and_it_stays_hidden_while_the_pointer_stays(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, true);
    hover(cx, "pin");
    frame(cx, 16);
    let shown = tooltip(cx).expect("shown (motion zeroed: no delay)");

    // Moving about on the control keeps the one tooltip where it is: no flicker.
    let pin = bounds(cx, "pin").expect("drawn");
    panels_support::point_at(cx, pin.origin + gpui::point(gpui::px(2.), gpui::px(2.)));
    frame(cx, 16);
    assert_eq!(tooltip(cx), Some(shown), "steady");

    let at = pin.center();
    cx.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.run_until_parked();
    frame(cx, 16);
    assert!(tooltip(cx).is_none(), "a press hid it");
    frame(cx, 1000);
    assert!(
        tooltip(cx).is_none(),
        "and it stays hidden while the pointer stays"
    );
}

#[gpui::test]
fn a_tooltip_is_not_an_accessibility_node_its_control_is_named(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, true);
    assert_eq!(press(cx, "tab"), "host:members");
    assert!(tooltip(cx).is_some(), "showing");
    let tree = a11y(cx);
    let nodes: Vec<_> = tree.root.walk().into_iter().map(|(_, n)| n).collect();
    assert!(
        nodes.iter().all(|n| n.role != "Tooltip"),
        "no tooltip node: {}",
        tree.root.outline()
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.role == "Button" && n.label.as_deref() == Some("Members")),
        "the control says it: {}",
        tree.root.outline()
    );
}
