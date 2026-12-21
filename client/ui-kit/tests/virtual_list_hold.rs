//! A row held hovered by a part of it drawn outside its plate (a message's hover toolbar over the
//! row above), in a headless window: the hold is known by the owner's key and follows its row,
//! and goes whenever the part can no longer be under the pointer (the row deleted, scrolled out
//! of the list, everything reset), or when the part is left (its own key only). A held row that
//! only moves keeps its hold, so the part never blinks.

mod list_support;

use gpui::TestAppContext;
use kizuna_ui_kit::virtual_list::VirtualList;
use list_support::history::MESSAGES;
use list_support::{edit, list, open, row_bounds, wheel};

/// A row on screen, away from the edges.
fn on_screen(
    view: &gpui::Entity<list_support::Channel>,
    cx: &mut gpui::VisualTestContext,
) -> usize {
    let reading = list(view, cx, VirtualList::rows_on_screen);
    reading[reading.len() / 2]
}

#[gpui::test]
fn a_hold_is_kept_until_its_own_key_lets_go(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(7, row, cx));
    assert_eq!(list(&view, cx, VirtualList::held_hover), Some(row));
    // Drawn again where it was: still held.
    edit(&view, cx, |_, cx| cx.notify());
    assert_eq!(list(&view, cx, VirtualList::held_hover), Some(row));
    // Another row's part left late: this hold stays.
    edit(&view, cx, |l, cx| l.release_hover(8, cx));
    assert_eq!(list(&view, cx, VirtualList::held_hover), Some(row));
    edit(&view, cx, |l, cx| l.release_hover(7, cx));
    assert_eq!(list(&view, cx, VirtualList::held_hover), None);
}

#[gpui::test]
fn a_row_not_drawn_is_not_held(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    // Loaded but far above what shows.
    let first = list(&view, cx, VirtualList::first_loaded);
    edit(&view, cx, |l, cx| l.hold_hover(1, first, cx));
    assert_eq!(list(&view, cx, VirtualList::held_hover), None);
}

#[gpui::test]
fn a_held_row_deleted_or_reset_is_let_go(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(1, row, cx));
    edit(&view, cx, |l, cx| l.remove(row, cx));
    assert_eq!(list(&view, cx, VirtualList::held_hover), None, "deleted");

    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(2, row, cx));
    let loaded = list(&view, cx, VirtualList::loaded);
    edit(&view, cx, |l, cx| l.reset(MESSAGES - loaded, loaded, cx));
    assert_eq!(list(&view, cx, VirtualList::held_hover), None, "reset");
}

#[gpui::test]
fn a_held_row_scrolled_away_is_let_go(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(1, row, cx));
    // The wheel passes the toolbar: the row scrolls out of the list, its part with it.
    wheel(cx, 3_000.0);
    assert!(row_bounds(cx, row).is_none(), "scrolled fully away");
    assert_eq!(list(&view, cx, VirtualList::held_hover), None);
}

#[gpui::test]
fn a_held_row_that_only_moves_stays_held(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(1, row, cx));
    let before = row_bounds(cx, row).expect("drawn");
    // A new message at the bottom lifts every row: the part moves with its row, still held.
    edit(&view, cx, |l, cx| l.push(1, cx));
    let lifted = row_bounds(cx, row).expect("still drawn");
    assert_ne!(lifted.top(), before.top(), "the row moved");
    assert_eq!(
        list(&view, cx, VirtualList::held_hover),
        Some(row),
        "pushed"
    );
    // A few pixels of scroll glide: still held.
    wheel(cx, 6.0);
    let moved = row_bounds(cx, row).expect("still drawn");
    assert_ne!(moved.top(), lifted.top(), "the row moved again");
    assert_eq!(
        list(&view, cx, VirtualList::held_hover),
        Some(row),
        "scrolled"
    );
}

#[gpui::test]
fn a_hold_never_passes_to_another_row(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(1, row, cx));
    // Rows put in above: the held row is further down the set now, wherever it shows.
    edit(&view, cx, |l, cx| l.splice(0..0, 3, cx));
    let held = list(&view, cx, VirtualList::held_hover);
    assert!(
        held.is_none() || held == Some(row + 3),
        "the hold follows its row or goes, never stays on another: {held:?}"
    );
    // A row taken out above.
    let row = on_screen(&view, cx);
    edit(&view, cx, |l, cx| l.hold_hover(2, row, cx));
    edit(&view, cx, |l, cx| l.splice(0..1, 0, cx));
    let held = list(&view, cx, VirtualList::held_hover);
    assert!(
        held.is_none() || held == Some(row - 1),
        "the hold follows its row or goes, never stays on another: {held:?}"
    );
}
