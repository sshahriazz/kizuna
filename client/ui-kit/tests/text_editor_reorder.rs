//! Moving blocks by their handle in a headless GPUI window (K8b; docs/04 §7.3 rows 64, 66, 67,
//! §10.2 *Dragging*): a press opens the block menu (even with no frame between the press and
//! the release; a release that was missed ends the press quietly), a drag picks the blocks up
//! (a placeholder in place, a preview under the pointer) and a drop line shows where they land
//! (editor blocks open no gap), a drop moves them and tints them, Esc or letting go outside
//! puts them back. End states are checked with motion zeroed; the tint with real motion and
//! under reduce motion. A read-only field has no handle.

mod editor_support;

use editor_support::menus::{menu_items, open_reduced, select, settle};
use editor_support::{debug, focused, open, rich};
use gpui::{
    Bounds, Entity, InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point, TestAppContext, VisualTestContext, point, px,
};
use kizuna_ui_kit::{ActiveTheme as _, TextEditor, theme};

/// Three lines, "one", "two", "three": each one's caret row (its first character's).
fn three_lines(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> [Bounds<Pixels>; 3] {
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("two");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("three");
    [1, 5, 9].map(|at| {
        view.read_with(cx, |v, _| v.caret_bounds(at))
            .expect("laid out")
    })
}

/// The handle beside the line whose caret row is `row`, once the pointer is over it.
fn handle_at(cx: &mut VisualTestContext, row: Bounds<Pixels>) -> Bounds<Pixels> {
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    cx.debug_bounds("block-handle").expect("the handle shows")
}

/// Presses the handle of the line at `row` and moves past the drag threshold: the blocks are
/// picked up. The pointer, where it is.
fn pick_up(cx: &mut VisualTestContext, row: Bounds<Pixels>) -> Point<Pixels> {
    let handle = handle_at(cx, row);
    cx.simulate_mouse_down(handle.center(), MouseButton::Left, Modifiers::none());
    let lifted = handle.center() + point(px(0.0), row.size.height / 2.);
    cx.simulate_mouse_move(lifted, Some(MouseButton::Left), Modifiers::none());
    lifted
}

/// Drags to `to` and lets go there.
fn drop_at(cx: &mut VisualTestContext, to: Point<Pixels>) {
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn picked(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> Option<std::ops::Range<usize>> {
    view.read_with(cx, |v, _| v.picked_up_lines())
}

fn menu_open(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.menu_open())
}

fn tint(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> f32 {
    cx.update(|_, cx| view.read(cx).drop_tint(cx))
}

fn zeroed(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        theme::set_motion_zeroed(true, cx);
        window.refresh();
    });
    cx.run_until_parked();
}

/// Nothing of a drag is left: no placeholder, no preview, no drop line.
fn no_drag(view: &Entity<TextEditor>, cx: &mut VisualTestContext) {
    assert_eq!(picked(view, cx), None);
    assert!(cx.debug_bounds("block-drag-preview").is_none());
    assert!(cx.debug_bounds("block-drop-line").is_none());
}

#[gpui::test]
fn the_block_handle_opens_the_block_menu_and_drags_blocks(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    let [first, _, last] = three_lines(&view, cx);
    let handle = handle_at(cx, first);
    assert_eq!(view.read_with(cx, |v, _| v.handle_line()), Some(0));
    // Its hit area is the whole gutter and at least the minimum target, centred on the line.
    let (gutter, target) = cx.update(|_, cx| (cx.theme().space.s6, cx.theme().size.min_target));
    assert_eq!(handle.size.width, gutter);
    assert!(handle.size.height >= target, "{handle:?}");
    assert!((handle.center().y - first.center().y).abs() < px(0.5));
    // A press and release opens the block menu for that line.
    cx.simulate_click(handle.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(menu_open(&view, cx));
    assert_eq!(
        menu_items(cx),
        [
            "Turn into",
            "Move up",
            "Move down",
            "Duplicate",
            "Delete block"
        ]
    );
    cx.simulate_keystrokes("escape");
    assert!(focused(&view, cx));
    // Dragging it below the last line moves the block there, in one undo step.
    pick_up(cx, first);
    drop_at(cx, point(handle.center().x, last.bottom() - px(1.0)));
    assert_eq!(debug(&view, cx), "two\nthree\none\n");
    assert!(!menu_open(&view, cx), "a drag is not a click");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(debug(&view, cx), "one\ntwo\nthree\n", "one undo step");
}

#[gpui::test]
fn a_press_and_release_with_no_frame_between_is_still_a_click(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    let [first, ..] = three_lines(&view, cx);
    let at = handle_at(cx, first).center();
    cx.update(|window, cx| {
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        window.dispatch_event(up.to_platform_input(), cx);
    });
    cx.run_until_parked();
    assert!(menu_open(&view, cx), "the release was seen");
    cx.simulate_keystrokes("escape");
    assert!(!menu_open(&view, cx));
    // A release missed altogether: the next move, with no button held, ends the press
    // quietly: no block menu where the pointer happens to be, never a drag.
    let at = handle_at(cx, first).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at + point(px(0.0), px(40.0)), None, Modifiers::none());
    assert!(!menu_open(&view, cx), "no menu after a missed release");
    // The press is over: a later move with the button down picks nothing up.
    cx.simulate_mouse_move(
        at + point(px(0.0), px(80.0)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    no_drag(&view, cx);
    assert_eq!(debug(&view, cx), "one\ntwo\nthree\n");
}

#[gpui::test]
fn a_picked_up_block_leaves_a_placeholder_and_a_drop_line_shows_where_it_lands(
    cx: &mut TestAppContext,
) {
    let (view, cx) = open(cx, rich);
    zeroed(cx);
    let [first, _, last] = three_lines(&view, cx);
    let lifted = pick_up(cx, first);
    // Row 64: in place, a placeholder at once; the preview follows the pointer directly.
    assert_eq!(picked(&view, cx), Some(0..1));
    let preview = cx.debug_bounds("block-drag-preview").expect("the preview");
    let further = lifted + point(px(0.0), px(4.0));
    cx.simulate_mouse_move(further, Some(MouseButton::Left), Modifiers::none());
    let moved = cx.debug_bounds("block-drag-preview").expect("the preview");
    assert_eq!(
        moved.origin - preview.origin,
        further - lifted,
        "no lag, no animation"
    );
    assert!(
        cx.debug_bounds("block-handle").is_none(),
        "the handle goes with it"
    );
    // Below the last line: the drop line is at the text's end (editor blocks open no gap).
    let below = point(lifted.x, last.bottom() - px(1.0));
    cx.simulate_mouse_move(below, Some(MouseButton::Left), Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.drop_target()), Some(3));
    let line = cx.debug_bounds("block-drop-line").expect("the drop line");
    assert!(
        (line.center().y - last.bottom()).abs() < px(1.0),
        "where it lands: {line:?} {last:?}"
    );
    // Row 66, its end: dropped, the block is in its new place at once and the tint has
    // settled; nothing of the drag is left.
    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(debug(&view, cx), "two\nthree\none\n");
    no_drag(&view, cx);
    assert_eq!(tint(&view, cx), 0.0);
}

#[gpui::test]
fn blocks_move_up_and_a_selection_moves_together(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    zeroed(cx);
    let [first, _, last] = three_lines(&view, cx);
    // Upward: the last line above the first.
    pick_up(cx, last);
    assert_eq!(picked(&view, cx), Some(2..3));
    drop_at(cx, point(first.left(), first.top() + px(1.0)));
    assert_eq!(debug(&view, cx), "three\none\ntwo\n");
    cx.simulate_keystrokes("secondary-z");
    // A selection over two lines: their handle picks both up.
    select(&view, cx, 0, 5);
    pick_up(cx, first);
    assert_eq!(picked(&view, cx), Some(0..2));
    drop_at(cx, point(first.left(), last.bottom() - px(1.0)));
    assert_eq!(debug(&view, cx), "three\none\ntwo\n");
}

#[gpui::test]
fn the_drop_tint_settles_and_a_drop_onto_itself_shows_none(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, false, rich);
    let [first, second, last] = three_lines(&view, cx);
    // Dropped where it was: nothing moves and nothing is tinted.
    pick_up(cx, second);
    drop_at(cx, second.center());
    assert_eq!(debug(&view, cx), "one\ntwo\nthree\n");
    assert_eq!(tint(&view, cx), 0.0, "no move, no tint");
    no_drag(&view, cx);
    // Moved: the drop tint shows on it, then settles back to the field.
    pick_up(cx, first);
    drop_at(cx, point(first.left(), last.bottom() - px(1.0)));
    assert_eq!(debug(&view, cx), "two\nthree\none\n");
    assert!(
        tint(&view, cx) > 0.5,
        "the drop tint shows on the moved block"
    );
    settle(cx);
    assert_eq!(tint(&view, cx), 0.0, "then settles back to the field");
}

#[gpui::test]
fn under_reduce_motion_no_tint_shows(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, true, rich);
    let [first, _, last] = three_lines(&view, cx);
    pick_up(cx, first);
    assert!(
        cx.debug_bounds("block-drag-preview").is_some(),
        "the preview is the same"
    );
    drop_at(cx, point(first.left(), last.bottom() - px(1.0)));
    assert_eq!(debug(&view, cx), "two\nthree\none\n");
    assert_eq!(tint(&view, cx), 0.0, "no tint");
}

#[gpui::test]
fn esc_puts_the_blocks_back_at_once(cx: &mut TestAppContext) {
    let (view, cx) = open_reduced(cx, false, rich);
    let [first, _, last] = three_lines(&view, cx);
    let lifted = pick_up(cx, first);
    let below = point(lifted.x, last.bottom() - px(1.0));
    cx.simulate_mouse_move(below, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_keystrokes("escape");
    // Row 67: the preview and the drop line go at once, with no frame between.
    no_drag(&view, cx);
    // Letting go now changes nothing.
    cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(debug(&view, cx), "one\ntwo\nthree\n");
    assert!(!menu_open(&view, cx));
    assert!(focused(&view, cx));
}

#[gpui::test]
fn esc_during_a_press_that_has_not_moved_ends_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    let [first, ..] = three_lines(&view, cx);
    let at = handle_at(cx, first).center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(!menu_open(&view, cx), "no block menu after Esc");
    no_drag(&view, cx);
    assert_eq!(debug(&view, cx), "one\ntwo\nthree\n");
    assert!(focused(&view, cx));
}

#[gpui::test]
fn letting_go_outside_the_field_puts_the_blocks_back(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, rich);
    zeroed(cx);
    let [first, ..] = three_lines(&view, cx);
    let lifted = pick_up(cx, first);
    let field = cx.debug_bounds("text-editor-frame").expect("the frame");
    drop_at(cx, point(lifted.x, field.bottom() + first.size.height * 4.));
    assert_eq!(debug(&view, cx), "one\ntwo\nthree\n");
    no_drag(&view, cx);
    assert_eq!(tint(&view, cx), 0.0);
}

#[gpui::test]
fn a_read_only_field_has_no_handle(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |cx| TextEditor::rich("Message", cx).read_only(true));
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.update_editor(cx, |e| {
                e.insert_text("one");
                e.newline();
                e.insert_text("two");
            });
        });
    });
    cx.run_until_parked();
    let row = view
        .read_with(cx, |v, _| v.caret_bounds(1))
        .expect("laid out");
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    assert_eq!(view.read_with(cx, |v, _| v.handle_line()), None);
    assert!(cx.debug_bounds("block-handle").is_none());
    // Its context menu has no Block submenu either.
    cx.simulate_keystrokes("shift-f10");
    let items = menu_items(cx);
    assert!(!items.iter().any(|i| i == "Block"), "{items:?}");
}
