//! K13's motion in a headless window (docs/04 §7.3 rows 42–44, §7.1 rule 6): a switch's knob
//! turned back mid-way turns from where it is, without a jump; the segmented plate and the tab
//! bar glide to the new choice and rest there; under reduce motion each is at its end at once.
//! Frames are delivered by hand.

mod choices_support;

use choices_support::{bounds, click, frame, open, settle};
use gpui::{Pixels, TestAppContext, VisualTestContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y;

/// How far a switch's knob travels across its track.
fn travel(cx: &mut VisualTestContext) -> f32 {
    cx.update(|_, cx| {
        let s = &cx.theme().size.switch;
        f32::from(s.width - s.knob - s.inset * 2.0)
    })
}

fn x(cx: &mut VisualTestContext, name: &'static str) -> f32 {
    f32::from(bounds(cx, name).origin.x)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

#[gpui::test]
fn a_switch_turned_back_mid_way_turns_from_where_its_knob_is(cx: &mut TestAppContext) {
    let t = open(cx);
    let distance = travel(t.cx);
    let off = x(t.cx, "wifi-knob");
    click(t.cx, "wifi");
    assert!(
        near(x(t.cx, "wifi-knob"), off),
        "nothing has moved before a frame"
    );
    for _ in 0..3 {
        frame(t.cx, 16);
    }
    let mid = x(t.cx, "wifi-knob");
    assert!(
        mid > off + 0.5 && mid < off + distance - 0.5,
        "on its way: {mid} between {off} and {}",
        off + distance
    );
    click(t.cx, "wifi");
    assert!(!t.values.wifi.get());
    frame(t.cx, 16);
    let turned = x(t.cx, "wifi-knob");
    assert!(
        (turned - mid).abs() < distance / 4.0,
        "it turns from where it was ({mid}), not from an end ({turned})"
    );
    settle(t.cx);
    assert!(near(x(t.cx, "wifi-knob"), off), "back off");
}

#[gpui::test]
fn a_switch_comes_to_rest_at_the_end_of_its_track(cx: &mut TestAppContext) {
    let t = open(cx);
    let distance = travel(t.cx);
    let off = x(t.cx, "wifi-knob");
    click(t.cx, "wifi");
    settle(t.cx);
    assert!(near(x(t.cx, "wifi-knob"), off + distance));
}

#[gpui::test]
fn the_segmented_plate_glides_to_the_new_choice(cx: &mut TestAppContext) {
    let t = open(cx);
    let (first, last) = (x(t.cx, "mode-0"), x(t.cx, "mode-2"));
    assert!(
        near(x(t.cx, "mode-plate"), first),
        "under the chosen option"
    );
    click(t.cx, "mode-2");
    assert_eq!(t.values.mode.get(), Some(2));
    frame(t.cx, 16);
    frame(t.cx, 16);
    let between = x(t.cx, "mode-plate");
    assert!(
        between > first + 0.5 && between < last - 0.5,
        "on its way: {between}"
    );
    settle(t.cx);
    assert!(
        near(x(t.cx, "mode-plate"), last),
        "at rest under the new choice"
    );
}

#[gpui::test]
fn the_tab_bar_glides_fitting_its_width_then_rests_in_its_tab(cx: &mut TestAppContext) {
    let t = open(cx);
    assert!(
        t.cx.debug_bounds("sections-bar").is_none(),
        "at rest it is the tab's own"
    );
    click(t.cx, "sections-3");
    assert_eq!(t.values.section.get(), 3);
    frame(t.cx, 16);
    frame(t.cx, 16);
    let (from, to) = (bounds(t.cx, "sections-0"), bounds(t.cx, "sections-3"));
    let bar = bounds(t.cx, "sections-bar");
    assert!(
        bar.origin.x > from.origin.x && bar.origin.x < to.origin.x,
        "on its way: {bar:?}"
    );
    settle(t.cx);
    assert!(
        t.cx.debug_bounds("sections-bar").is_none(),
        "back in the selected tab"
    );
}

#[gpui::test]
fn under_reduce_motion_each_is_at_its_end_at_once(cx: &mut TestAppContext) {
    let t = open(cx);
    t.cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    let distance = travel(t.cx);
    let off = x(t.cx, "wifi-knob");
    click(t.cx, "wifi");
    frame(t.cx, 0);
    assert!(
        near(x(t.cx, "wifi-knob"), off + distance),
        "the knob is across at once"
    );
    click(t.cx, "mode-2");
    frame(t.cx, 0);
    assert!(
        near(x(t.cx, "mode-plate"), x(t.cx, "mode-2")),
        "the plate is there at once"
    );
    click(t.cx, "sections-3");
    frame(t.cx, 0);
    let moving: Option<gpui::Bounds<Pixels>> = t.cx.debug_bounds("sections-bar");
    assert!(moving.is_none(), "the bar is in its tab at once");
}
