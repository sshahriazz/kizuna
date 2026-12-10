//! Sheets and attached panels in motion, in a headless window (docs/04 §9.9 *Sheet* and
//! *Popover*, §7.3 rows 5 and 9): a sheet comes to rest against the window's right edge, full
//! height and `size-sheet` wide (in a compact window against the bottom edge, full width),
//! sliding in from beyond it; under reduce motion it is in place at once and fades; it traps
//! Tab and gives focus back on Esc (with its ×'s tooltip showing, the first Esc hides the
//! tooltip and the second closes the sheet). A popover enters moving away from its trigger,
//! always on the same side of it: it never flips mid-entrance.

mod panels_support;

use gpui::{Pixels, TestAppContext, VisualTestContext, px, size};
use kizuna_ui_kit::ActiveTheme as _;
use panels_support::{Host, bounds, focused, open, open_by_keyboard, press, settle, walk};

/// Within a pixel (layout rounds).
fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(1.)
}

fn open_sheet(host: &gpui::Entity<Host>, cx: &mut VisualTestContext) {
    host.update_in(cx, |h, window, cx| h.open("sheet", window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_sheet_slides_in_to_the_right_edge_and_rests_there_full_height(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    let (width, viewport) = cx.update(|window, cx| (cx.theme().size.sheet, window.viewport_size()));
    open_sheet(&host, cx);
    let entering = bounds(cx, "sheet").expect("drawn as it enters");
    assert!(
        entering.left() > viewport.width - width,
        "it starts out beyond its place: {entering:?}"
    );
    panels_support::frame(cx, 16);
    let moving = bounds(cx, "sheet").expect("drawn");
    assert!(moving.left() < entering.left(), "sliding in: {moving:?}");
    settle(cx);
    let rest = bounds(cx, "sheet").expect("at rest");
    assert!(
        near(rest.right(), viewport.width),
        "against the right edge: {rest:?}"
    );
    assert!(near(rest.size.width, width), "size-sheet wide");
    assert!(
        near(rest.top(), Pixels::ZERO) && near(rest.size.height, viewport.height),
        "full height: {rest:?}"
    );
}

#[gpui::test]
fn in_a_compact_window_a_sheet_rests_against_the_bottom_edge(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    cx.simulate_resize(size(px(600.), px(400.)));
    cx.run_until_parked();
    let (fraction, viewport) = cx.update(|window, cx| {
        (
            cx.theme().layout.compact_sheet_height_fraction,
            window.viewport_size(),
        )
    });
    open_sheet(&host, cx);
    let rest = bounds(cx, "sheet").expect("in place at once (motion zeroed)");
    assert!(
        near(rest.bottom(), viewport.height),
        "against the bottom: {rest:?}"
    );
    assert!(near(rest.left(), Pixels::ZERO) && near(rest.size.width, viewport.width));
    assert!(
        near(rest.size.height, viewport.height * fraction),
        "{rest:?}"
    );
}

#[gpui::test]
fn under_reduce_motion_a_sheet_is_in_place_at_once(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let viewport = cx.update(|window, _| window.viewport_size());
    open_sheet(&host, cx);
    let first = bounds(cx, "sheet").expect("drawn");
    assert!(near(first.right(), viewport.width), "no slide: {first:?}");
    settle(cx);
    assert_eq!(bounds(cx, "sheet"), Some(first), "it only faded in");
}

#[gpui::test]
fn a_sheet_keeps_tab_inside_and_esc_gives_focus_back(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, true);
    open_by_keyboard(cx, "sheet");
    assert!(host.read_with(cx, |h, _| h.sheet.is_open()));
    assert_eq!(focused(cx), "sheet:close", "its × without a first control");
    let round = walk(cx, "tab", 3);
    assert!(round.iter().all(|at| at == "sheet:close"), "{round:?}");
    // The ×'s tooltip shows (keyboard focus): the first Esc hides it and the sheet stays; the
    // second closes the sheet (WCAG 1.4.13).
    assert!(panels_support::tooltip(cx).is_some(), "the ×'s tooltip");
    assert_eq!(
        press(cx, "escape"),
        "sheet:close",
        "the tooltip hid; focus stays"
    );
    assert!(panels_support::tooltip(cx).is_none());
    assert!(
        host.read_with(cx, |h, _| h.sheet.is_open()),
        "the sheet stays"
    );
    assert_eq!(press(cx, "escape"), "host:sheet");
    assert!(!host.read_with(cx, |h, _| h.sheet.is_open()));
}

#[gpui::test]
fn a_popover_enters_moving_away_from_its_trigger_and_never_flips(cx: &mut TestAppContext) {
    let (host, cx) = open(cx, false);
    let trigger = bounds(cx, "open-popover").expect("drawn");
    host.update_in(cx, |h, window, cx| h.open("popover", window, cx));
    cx.run_until_parked();
    let mut last = bounds(cx, "popover").expect("drawn as it enters").top();
    // It starts closer by its entrance's move, which is no more than its `space-1` gap.
    let below = |top: Pixels| top + px(0.5) >= trigger.bottom();
    assert!(below(last), "below its trigger from the start: {last:?}");
    for _ in 0..30 {
        panels_support::frame(cx, 16);
        let top = bounds(cx, "popover").expect("drawn").top();
        assert!(below(top), "never flipped above: {top:?}");
        assert!(
            top + px(0.01) >= last,
            "only moving away: {top:?} after {last:?}"
        );
        last = top;
    }
    let gap = cx.update(|_, cx| cx.theme().space.s1);
    assert!(
        near(last, trigger.bottom() + gap),
        "at rest `space-1` below"
    );
}
