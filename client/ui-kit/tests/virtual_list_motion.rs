//! The virtual list's motion (docs/04 §7.3 rows 23, 25, 30, 35) in a headless window with
//! motion on: a new message (your own send or one that came in, one path) makes room at once
//! and fades in, with nothing moving while it fades; a row scrolled back to doesn't fade again,
//! and one scrolled away mid-fade carries on from where it was; an arrival that never drew
//! doesn't play late; reduce motion keeps the fade (the reduced one); a deleted row fades where
//! it is and then its gap closes; going back to the newest glides when near and jumps when far
//! or under reduce motion. Frames are delivered by hand.

mod list_support;

use gpui::TestAppContext;
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::virtual_list::{VirtualList, VirtualListEvent};
use list_support::history::MESSAGES;
use list_support::{edit, events, list, open_with, play, row_bounds, shows, wheel};

const NEWEST: usize = MESSAGES - 1;
/// Longer than any fade or glide in any identity.
const SETTLED_MS: u64 = 2_000;

fn opacity(
    view: &gpui::Entity<list_support::Channel>,
    cx: &mut gpui::VisualTestContext,
    position: usize,
) -> Option<f32> {
    list(view, cx, |l| l.drawn_opacity(position))
}

#[gpui::test]
fn a_new_message_makes_room_at_once_and_fades_in(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    edit(&view, cx, |l, cx| l.push(1, cx));
    // Room is made in the first frame: the new row is laid out whole at the bottom...
    assert!(shows(cx, NEWEST + 1), "in place at once");
    let fading = opacity(&view, cx, NEWEST + 1).expect("drawn");
    assert!(fading < 1.0, "fades in: {fading}");
    // ...and nothing moves (or wraps again) while it fades.
    let arrived = row_bounds(cx, NEWEST + 1);
    let above = row_bounds(cx, NEWEST);
    let mut last = fading;
    for _ in 0..8 {
        play(cx, 16);
        assert_eq!(row_bounds(cx, NEWEST + 1), arrived);
        assert_eq!(row_bounds(cx, NEWEST), above);
        let now = opacity(&view, cx, NEWEST + 1).expect("drawn");
        assert!(now >= last, "only ever more opaque: {last} → {now}");
        last = now;
    }
    play(cx, SETTLED_MS);
    assert_eq!(opacity(&view, cx, NEWEST + 1), Some(1.0));
    assert_eq!(row_bounds(cx, NEWEST + 1), arrived);
}

#[gpui::test]
fn a_row_scrolled_back_to_does_not_fade_again(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    edit(&view, cx, |l, cx| l.push(1, cx));
    play(cx, SETTLED_MS);
    // Far enough up that it is no longer drawn, then back.
    for _ in 0..8 {
        wheel(cx, 400.0);
    }
    assert_eq!(
        opacity(&view, cx, NEWEST + 1),
        None,
        "out of the drawn rows"
    );
    for _ in 0..8 {
        wheel(cx, -400.0);
    }
    assert!(shows(cx, NEWEST + 1));
    assert_eq!(opacity(&view, cx, NEWEST + 1), Some(1.0), "no replay");
}

#[gpui::test]
fn a_row_scrolled_away_mid_fade_carries_on_when_back(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    edit(&view, cx, |l, cx| l.push(1, cx));
    play(cx, 32);
    let was = opacity(&view, cx, NEWEST + 1).expect("drawn");
    assert!(was < 1.0, "mid-fade: {was}");
    for _ in 0..8 {
        wheel(cx, 400.0);
    }
    assert_eq!(
        opacity(&view, cx, NEWEST + 1),
        None,
        "out of the drawn rows"
    );
    for _ in 0..8 {
        wheel(cx, -400.0);
    }
    let back = opacity(&view, cx, NEWEST + 1).expect("drawn again");
    assert!(back >= was, "no restart from nothing: {was} → {back}");
    play(cx, SETTLED_MS);
    assert_eq!(opacity(&view, cx, NEWEST + 1), Some(1.0));
}

#[gpui::test]
fn an_arrival_that_never_drew_does_not_play_late(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    // It arrives at the bottom, but the view leaves for an older row before the next frame.
    edit(&view, cx, |l, cx| {
        l.push(1, cx);
        l.select(NEWEST - 150, cx);
    });
    assert_eq!(opacity(&view, cx, NEWEST + 1), None, "never drawn");
    play(cx, SETTLED_MS);
    // Far: back down is a jump, and the row is simply there.
    edit(&view, cx, VirtualList::jump_to_latest);
    assert!(shows(cx, NEWEST + 1));
    assert_eq!(
        opacity(&view, cx, NEWEST + 1),
        Some(1.0),
        "nothing catches up"
    );
}

#[gpui::test]
fn reduce_motion_keeps_the_arrival_fade(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    edit(&view, cx, |l, cx| l.push(1, cx));
    assert!(shows(cx, NEWEST + 1), "in place at once");
    let fading = opacity(&view, cx, NEWEST + 1).expect("drawn");
    assert!(fading < 1.0, "still fades (the reduced fade): {fading}");
    play(cx, SETTLED_MS);
    assert_eq!(opacity(&view, cx, NEWEST + 1), Some(1.0));
}

#[gpui::test]
fn a_deleted_row_fades_where_it_is_then_its_gap_closes(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    events(&view, cx);
    let gone = NEWEST - 2;
    let below = row_bounds(cx, NEWEST).expect("drawn");
    edit(&view, cx, |l, cx| l.remove(gone, cx));
    play(cx, 16);
    // Fading: still there, still in its place, and the rows around it stay put.
    let fading = opacity(&view, cx, gone).expect("still drawn");
    assert!(fading < 1.0, "fades out: {fading}");
    assert_eq!(row_bounds(cx, NEWEST), Some(below));
    assert!(events(&view, cx).is_empty(), "not removed yet");
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES);
    // Then it is taken out and the gap closes at once.
    play(cx, SETTLED_MS);
    assert_eq!(events(&view, cx), [VirtualListEvent::Removed(gone)]);
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES - 1);
    assert!(
        shows(cx, NEWEST - 1),
        "the newest row, one position lower, at the bottom"
    );
    assert!(list(&view, cx, VirtualList::is_at_bottom));
}

#[gpui::test]
fn reduce_motion_takes_a_deleted_row_out_at_once(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    events(&view, cx);
    edit(&view, cx, |l, cx| l.remove(NEWEST - 2, cx));
    assert_eq!(events(&view, cx), [VirtualListEvent::Removed(NEWEST - 2)]);
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES - 1);
}

#[gpui::test]
fn going_back_to_the_newest_glides_when_near(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    wheel(cx, 300.0);
    assert!(!list(&view, cx, VirtualList::is_at_bottom));
    edit(&view, cx, VirtualList::jump_to_latest);
    assert!(
        !list(&view, cx, VirtualList::is_at_bottom),
        "on its way, not there in one frame"
    );
    let mut frames = 0;
    while !list(&view, cx, VirtualList::is_at_bottom) && frames < 200 {
        play(cx, 16);
        frames += 1;
    }
    assert!(frames > 2, "glided over {frames} frames");
    assert!(list(&view, cx, VirtualList::is_at_bottom));
    assert!(shows(cx, NEWEST));
}

#[gpui::test]
fn going_back_from_far_up_jumps(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    // More than two screens up.
    for _ in 0..8 {
        wheel(cx, 400.0);
    }
    edit(&view, cx, VirtualList::jump_to_latest);
    assert!(list(&view, cx, VirtualList::is_at_bottom), "at once");
    assert!(shows(cx, NEWEST));
}

#[gpui::test]
fn going_back_under_reduce_motion_jumps(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    cx.update(|_, cx| a11y::set_reduce_motion(true, cx));
    wheel(cx, 300.0);
    edit(&view, cx, VirtualList::jump_to_latest);
    assert!(list(&view, cx, VirtualList::is_at_bottom), "at once");
    assert!(shows(cx, NEWEST));
}

#[gpui::test]
fn the_wheel_takes_over_from_a_glide(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    wheel(cx, 300.0);
    edit(&view, cx, VirtualList::jump_to_latest);
    play(cx, 16);
    wheel(cx, 200.0);
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    play(cx, SETTLED_MS);
    assert_eq!(
        list(&view, cx, VirtualList::rows_on_screen),
        reading,
        "left where the wheel put it"
    );
    assert!(!list(&view, cx, VirtualList::is_at_bottom));
}
