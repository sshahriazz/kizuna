//! The virtual list's height estimates for history that loads while the reader scrolls, in a
//! headless window: the page is counted at the mean once the reader has left the list still for
//! `delay-list-settle`, never mid-flick (each hint lays the overdraw out again, so a hint
//! mid-flick made the flick's slowest frames); a page that loads after the reader stopped is
//! counted in its first render. The list waits with frame callbacks alone (no render), and
//! stops asking for them once hinted. History loaded on a list nobody scrolled is counted at
//! once (`virtual_list.rs`), and a new width at once (`virtual_list_window.rs`).

mod list_support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::virtual_list::VirtualList;
use list_support::history::PAGE;
use list_support::{Channel, edit, frame_only, list, open, wheel};

/// One display frame at 60 Hz.
const FRAME_MS: u64 = 16;

fn scroll_max(view: &Entity<Channel>, cx: &mut VisualTestContext) -> f32 {
    f32::from(list(view, cx, VirtualList::scroll_max))
}

/// What a page of rows adds to the bar at the mean height.
fn page_height(view: &Entity<Channel>, cx: &mut VisualTestContext) -> f32 {
    let estimate = list(view, cx, VirtualList::row_estimate).expect("rows were drawn");
    f32::from(estimate) * PAGE as f32
}

/// `delay-list-settle`.
fn settle(cx: &mut VisualTestContext) -> Duration {
    cx.update(|_, cx| cx.theme().motion.delay.list_settle)
}

/// Display frames until the list has been still for `delay-list-settle`.
fn frames_to_settle(cx: &mut VisualTestContext) -> u64 {
    let ms = u64::try_from(settle(cx).as_millis()).expect("a short delay");
    ms.div_ceil(FRAME_MS)
}

/// Scrolled up a little, the way a page of history loads mid-scroll (the reader moved).
fn scrolled_with_a_page_loaded(view: &Entity<Channel>, cx: &mut VisualTestContext) -> f32 {
    wheel(cx, 300.0);
    let before = scroll_max(view, cx);
    edit(view, cx, |l, cx| l.prepend(PAGE, cx));
    before
}

fn assert_hinted(grown: f32, page: f32, when: &str) {
    assert!(
        grown > page * 0.6 && grown < page * 1.4,
        "hinted {when}: grew by {grown} for a page of {page}"
    );
}

fn assert_not_hinted(grown: f32, page: f32, when: &str) {
    assert!(
        grown < page * 0.1,
        "not hinted {when}: grew by {grown} (a page is {page})"
    );
}

#[gpui::test]
fn history_loaded_mid_scroll_is_counted_once_scrolling_settles(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let page = page_height(&view, cx);
    let before = scrolled_with_a_page_loaded(&view, cx);
    let frames = frames_to_settle(cx);
    // Display frames with nothing to redraw, until just short of the settle time: the page
    // counts at zero (nothing of it was drawn).
    for _ in 1..frames {
        frame_only(cx, FRAME_MS);
    }
    assert_not_hinted(
        scroll_max(&view, cx) - before,
        page,
        "before the list settles",
    );
    // The frame that passes it: the list draws once and the bar counts the page at the mean.
    frame_only(cx, FRAME_MS);
    assert_hinted(scroll_max(&view, cx) - before, page, "once settled");
    assert_eq!(
        frame_only(cx, FRAME_MS),
        0,
        "nothing waits now: no frame callback left"
    );
}

#[gpui::test]
fn no_hint_lands_mid_flick(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let page = page_height(&view, cx);
    let before = scrolled_with_a_page_loaded(&view, cx);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    let frames = frames_to_settle(cx);
    // A flick: a wheel step every frame, for three times the settle time.
    for _ in 0..frames * 3 {
        frame_only(cx, FRAME_MS);
        wheel(cx, 20.0);
    }
    assert_ne!(
        list(&view, cx, VirtualList::rows_on_screen),
        reading,
        "the list scrolled"
    );
    assert_not_hinted(scroll_max(&view, cx) - before, page, "mid-flick");
    // The flick ends; the reader is still for the settle time, and then it is hinted.
    for _ in 0..frames {
        frame_only(cx, FRAME_MS);
    }
    assert_hinted(
        scroll_max(&view, cx) - before,
        page,
        "once the flick settled",
    );
    assert_eq!(frame_only(cx, FRAME_MS), 0, "no frame callback left");
}

#[gpui::test]
fn history_loaded_after_the_reader_stopped_is_counted_in_its_first_render(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let page = page_height(&view, cx);
    wheel(cx, 300.0);
    let before = scroll_max(&view, cx);
    // The reader stops; the settle time passes with nothing waiting (no frames needed).
    let settle = settle(cx);
    cx.executor().advance_clock(settle);
    edit(&view, cx, |l, cx| l.prepend(PAGE, cx));
    assert_hinted(scroll_max(&view, cx) - before, page, "in its first render");
}
