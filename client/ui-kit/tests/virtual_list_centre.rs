//! A jump to a row shows it in the middle of the list (docs/04 §7.3 row 22), drawn already or
//! not, as near as the ends let it, and it is the keyboard's place; a wheel turned at once
//! wins over the jump.

mod list_support;

use gpui::{TestAppContext, VisualTestContext, px};
use kizuna_ui_kit::virtual_list::VirtualList;
use list_support::history::{MESSAGES, PAGE};
use list_support::{edit, frame, list, open, row_bounds, shows, wheel};

const NEWEST: usize = MESSAGES - 1;

/// How far the middle of the row at `position` is from the middle of the list.
fn off(cx: &mut VisualTestContext, position: usize) -> f32 {
    let view = frame(cx);
    let row = row_bounds(cx, position).expect("the row is drawn");
    f32::from((row.center().y - view.center().y).abs())
}

#[gpui::test]
fn a_row_far_away_lands_in_the_middle_with_the_keyboards_place(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let far = NEWEST - PAGE / 2;
    assert!(row_bounds(cx, far).is_none(), "not drawn before");
    edit(&view, cx, |l, cx| l.show_centred(far, cx));
    assert!(off(cx, far) <= 1.0, "{}", off(cx, far));
    assert_eq!(list(&view, cx, VirtualList::active), Some(far));
}

#[gpui::test]
fn a_row_on_screen_moves_to_the_middle_too(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    wheel(cx, 1_500.0);
    let top = list(&view, cx, VirtualList::rows_on_screen)[0];
    assert!(off(cx, top) > 40.0);
    edit(&view, cx, |l, cx| l.show_centred(top, cx));
    assert!(off(cx, top) <= 1.0, "{}", off(cx, top));
}

#[gpui::test]
fn the_newest_rows_stay_at_the_bottom_and_a_wheel_wins(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    // The second newest can't reach the middle: the list ends under it.
    edit(&view, cx, |l, cx| l.show_centred(NEWEST - 1, cx));
    assert!(shows(cx, NEWEST) && shows(cx, NEWEST - 1));
    let far = NEWEST - PAGE / 2;
    edit(&view, cx, |l, cx| l.show_centred(far, cx));
    wheel(cx, 120.0);
    assert!(off(cx, far) > 100.0, "the wheel moved it: {}", off(cx, far));
    assert!(row_bounds(cx, far).expect("drawn").top() > frame(cx).top() + px(100.0));
}
