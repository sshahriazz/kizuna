//! The virtual list as a window on long history, in a headless window: the owner loads newer
//! rows below what you read without the view jumping, is asked for them once until it recounts,
//! and shrinks the window (dropping loaded rows and recounting the unloaded ones) without a
//! fade landing on the wrong row; and the rows not yet measured are counted again at the new
//! mean after the width changes.

mod list_support;

use gpui::TestAppContext;
use kizuna_ui_kit::virtual_list::{VirtualList, VirtualListEvent};
use list_support::history::{MESSAGES, PAGE};
use list_support::{
    WINDOW, edit, events, list, open, open_with, play, resize, row_bounds, shows, wheel,
};

const NEWEST: usize = MESSAGES - 1;
/// Longer than any fade in any identity.
const SETTLED_MS: u64 = 2_000;

fn need_newer(events: &[VirtualListEvent]) -> usize {
    events
        .iter()
        .filter(|e| **e == VirtualListEvent::NeedNewer)
        .count()
}

#[gpui::test]
fn newer_rows_are_asked_for_once_until_the_owner_recounts(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    events(&view, cx);
    let before = list(&view, cx, VirtualList::first_loaded);
    edit(&view, cx, |l, cx| l.set_unloaded(before, 1_000, cx));
    assert_eq!(need_newer(&events(&view, cx)), 1);
    // Still near the newest loaded rows: no second ask while the first is out.
    wheel(cx, 100.0);
    wheel(cx, -100.0);
    edit(&view, cx, |l, cx| l.push(2, cx));
    assert_eq!(need_newer(&events(&view, cx)), 0);
    // The owner recounts (a load failed, or rows went): the list may ask again.
    edit(&view, cx, |l, cx| l.set_unloaded(before, 1_002, cx));
    assert_eq!(need_newer(&events(&view, cx)), 1);
}

#[gpui::test]
fn newer_rows_loaded_below_what_you_read_move_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let before = list(&view, cx, VirtualList::first_loaded);
    // A window: the newest 1,000 rows aren't loaded, and the view is at the end of what is.
    edit(&view, cx, |l, cx| l.set_unloaded(before, 1_000, cx));
    let reading = list(&view, cx, VirtualList::rows_on_screen);
    let anchor = reading[reading.len() / 2];
    let was = row_bounds(cx, anchor).expect("drawn");
    // The owner loads the next page below.
    edit(&view, cx, |l, cx| {
        let len = l.loaded();
        l.splice(len..len, PAGE, cx);
        l.set_unloaded(before, 1_000 - PAGE, cx);
    });
    assert_eq!(
        row_bounds(cx, anchor),
        Some(was),
        "no jump to the new page's end"
    );
    assert_eq!(list(&view, cx, VirtualList::rows_on_screen), reading);
    assert_eq!(list(&view, cx, VirtualList::loaded), 2 * PAGE);
}

#[gpui::test]
fn a_deleted_row_fading_through_a_window_shrink_is_the_row_removed(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    events(&view, cx);
    let gone = NEWEST - 2;
    edit(&view, cx, |l, cx| l.remove(gone, cx));
    play(cx, 16);
    assert!(list(&view, cx, |l| l.drawn_opacity(gone)).is_some_and(|o| o < 1.0));
    // Mid-fade, the owner shrinks its window: 50 old rows dropped, recounted as unloaded.
    edit(&view, cx, |l, cx| {
        let before = l.first_loaded();
        l.splice(0..50, 0, cx);
        l.set_unloaded(before + 50, 0, cx);
    });
    assert!(events(&view, cx).is_empty(), "still fading");
    play(cx, SETTLED_MS);
    assert_eq!(
        events(&view, cx),
        [VirtualListEvent::Removed(gone)],
        "the position the owner knows it by"
    );
    assert_eq!(list(&view, cx, VirtualList::total), MESSAGES - 1);
    assert_eq!(list(&view, cx, VirtualList::loaded), PAGE - 51);
}

#[gpui::test]
fn an_arrival_fading_through_a_window_shrink_stays_on_its_row(cx: &mut TestAppContext) {
    let (view, cx) = open_with(cx, true);
    edit(&view, cx, |l, cx| l.push(1, cx));
    edit(&view, cx, |l, cx| {
        let before = l.first_loaded();
        l.splice(0..50, 0, cx);
        l.set_unloaded(before + 50, 0, cx);
    });
    let fading = list(&view, cx, |l| l.drawn_opacity(NEWEST + 1)).expect("drawn");
    assert!(fading < 1.0, "the new row still fades: {fading}");
    assert_eq!(
        list(&view, cx, |l| l.drawn_opacity(NEWEST)),
        Some(1.0),
        "and only it"
    );
    play(cx, SETTLED_MS);
    assert_eq!(list(&view, cx, |l| l.drawn_opacity(NEWEST + 1)), Some(1.0));
    assert!(shows(cx, NEWEST + 1));
}

#[gpui::test]
fn a_new_width_counts_unmeasured_rows_at_the_new_mean(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let wide = list(&view, cx, VirtualList::row_estimate).expect("rows were drawn");
    // Narrower: text wraps more, rows are taller.
    resize(cx, WINDOW.0 / 2.0);
    let narrow = list(&view, cx, VirtualList::row_estimate).expect("rows were drawn");
    assert!(narrow > wide, "{narrow:?} after {wide:?}");
    let max = f32::from(list(&view, cx, VirtualList::scroll_max));
    let rows = f32::from(narrow) * PAGE as f32;
    assert!(
        max > rows * 0.6 && max < rows * 1.4,
        "the bar counts the page at the new mean: {max} for {PAGE} rows at {narrow:?}"
    );
    assert!(shows(cx, NEWEST), "still at the newest");
}
