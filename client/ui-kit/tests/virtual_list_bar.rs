//! The virtual list's scrollbar (the bar on GPUI's `ListState`) in a headless window: dragging
//! the thumb scrolls the list with the list's height held steady while rows come into view and
//! get measured, a press on the track jumps there, and either one ends a glide to the newest
//! rows where the reader put the list, even a press and release within one frame.

mod list_support;

use gpui::{
    Bounds, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::scroll::{Thumb, Track};
use kizuna_ui_kit::virtual_list::VirtualList;
use list_support::{Channel, FRAME, edit, frame, list, open, open_with, play, wheel};

/// Longer than any glide in any identity.
const SETTLED_MS: u64 = 2_000;

/// The bar's track and thumb as they are drawn now.
fn bar(view: &gpui::Entity<Channel>, cx: &mut VisualTestContext) -> (Track, Thumb) {
    let track = Track {
        viewport: FRAME,
        max: f32::from(list(view, cx, VirtualList::scroll_max)),
        min_thumb: cx.update(|_, cx| f32::from(cx.theme().space.s8)),
    };
    let scrolled = f32::from(list(view, cx, VirtualList::scroll_offset));
    (track, track.thumb(scrolled).expect("the list overflows"))
}

/// A point on the bar, `y` px below the list's top.
fn on_bar(frame: Bounds<Pixels>, y: f32) -> Point<Pixels> {
    point(frame.right() - px(5.0), frame.top() + px(y))
}

/// Whether the rows on screen start within a screenful of `oldest`.
fn near_oldest(view: &gpui::Entity<Channel>, cx: &mut VisualTestContext, oldest: usize) -> bool {
    let rows = list(view, cx, VirtualList::rows_on_screen);
    rows.first()
        .is_some_and(|first| first.abs_diff(oldest) < 30)
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
}

fn drag(cx: &mut VisualTestContext, to: Point<Pixels>) {
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
}

fn release(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn dragging_the_thumb_scrolls_the_list(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let frame = frame(cx);
    let (track, thumb) = bar(&view, cx);
    let grip = on_bar(frame, thumb.top + thumb.height / 2.0);
    press(cx, grip);
    let to = point(grip.x, grip.y - px(100.0));
    drag(cx, to);
    release(cx, to);
    let expected = track.scrolled_for(thumb.top - 100.0);
    let scrolled = f32::from(list(&view, cx, VirtualList::scroll_offset));
    // Rows measured on the way differ from the estimate a little.
    let moved = track.max - expected;
    assert!(
        (scrolled - expected).abs() < moved * 0.15,
        "{scrolled} vs {expected}"
    );
    assert!(!list(&view, cx, VirtualList::is_at_bottom));
}

#[gpui::test]
fn the_lists_height_holds_while_the_thumb_is_held(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let frame = frame(cx);
    let (_, thumb) = bar(&view, cx);
    let grip = on_bar(frame, thumb.top + thumb.height / 2.0);
    press(cx, grip);
    drag(cx, point(grip.x, grip.y - px(150.0)));
    let held = list(&view, cx, VirtualList::scroll_max);
    // Rows come into view and get measured; the bar's length stays put under the pointer.
    drag(cx, point(grip.x, grip.y - px(200.0)));
    drag(cx, point(grip.x, grip.y - px(250.0)));
    assert_eq!(list(&view, cx, VirtualList::scroll_max), held);
    release(cx, point(grip.x, grip.y - px(250.0)));
}

#[gpui::test]
fn a_press_on_the_track_jumps_there(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let oldest = list(&view, cx, VirtualList::first_loaded);
    let near_top = on_bar(frame(cx), 4.0);
    press(cx, near_top);
    release(cx, near_top);
    // At the oldest loaded rows (the page before them loads, and they stay in view).
    assert!(near_oldest(&view, cx, oldest));
}

#[gpui::test]
fn a_drag_ends_a_glide_where_the_reader_puts_the_list(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    wheel(cx, 300.0);
    edit(&view, cx, VirtualList::jump_to_latest);
    play(cx, 16);
    let frame = frame(cx);
    let (_, thumb) = bar(&view, cx);
    let grip = on_bar(frame, thumb.top + thumb.height / 2.0);
    press(cx, grip);
    let to = point(grip.x, grip.y - px(60.0));
    drag(cx, to);
    release(cx, to);
    let put = list(&view, cx, VirtualList::rows_on_screen);
    play(cx, SETTLED_MS);
    assert!(
        !list(&view, cx, VirtualList::is_at_bottom),
        "the glide stopped"
    );
    assert_eq!(list(&view, cx, VirtualList::rows_on_screen), put);
}

#[gpui::test]
fn a_track_press_within_one_frame_ends_a_glide(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    wheel(cx, 300.0);
    edit(&view, cx, VirtualList::jump_to_latest);
    play(cx, 16);
    // Pressed and released before the next frame: the bar is no longer held when the glide
    // steps, but it moved the list.
    let oldest = list(&view, cx, VirtualList::first_loaded);
    let near_top = on_bar(frame(cx), 4.0);
    cx.simulate_mouse_move(near_top, None, Modifiers::none());
    cx.simulate_mouse_down(near_top, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(near_top, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    play(cx, SETTLED_MS);
    assert!(
        !list(&view, cx, VirtualList::is_at_bottom),
        "the glide stopped"
    );
    assert!(
        near_oldest(&view, cx, oldest),
        "left where the press put it"
    );
}
