//! Reordering by dragging (docs/04 §9.4 *Reordering*, §7.3 rows 64–67), in a headless window:
//! a row dragged onto another calls back with both places; a row that can't move can't be
//! picked up; a row from another list doesn't land; the picked-up row is told; the gap opens
//! and closes on a spring; the row marked dropped shows the drop tint, which settles.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Context, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::list_item::{list_item, reorder};
use kizuna_ui_kit::theme::Preferences;

type Log = Rc<RefCell<Vec<(usize, usize)>>>;

struct Lists {
    moved: Log,
    picked: Rc<RefCell<Vec<usize>>>,
    /// Row 0 of "roles" holds what was just dropped.
    dropped: Rc<Cell<bool>>,
}

impl Render for Lists {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let row = |list: &'static str, i: usize, enabled: bool| {
            let (moved, picked) = (Rc::clone(&self.moved), Rc::clone(&self.picked));
            reorder(
                (list, i),
                list,
                i,
                format!("Role {i}"),
                list_item((list, i + 100), format!("Role {i}")),
            )
            .enabled(enabled)
            .dropped(list == "roles" && i == 0 && self.dropped.get())
            .on_pick(move |from, _, _| picked.borrow_mut().push(from))
            .on_move(move |from, to, _, _| moved.borrow_mut().push((from, to)))
        };
        div()
            .size_full()
            .flex()
            .gap(px(40.))
            .child(
                div()
                    .w(px(200.))
                    .child(row("roles", 0, true))
                    .child(row("roles", 1, true))
                    .child(row("roles", 2, false)),
            )
            .child(div().w(px(200.)).child(row("other", 0, true)))
    }
}

fn open(cx: &mut TestAppContext) -> (Log, Rc<RefCell<Vec<usize>>>, &mut VisualTestContext) {
    let (moved, picked, _, cx) = open_with(cx);
    (moved, picked, cx)
}

type Opened<'a> = (
    Log,
    Rc<RefCell<Vec<usize>>>,
    Rc<Cell<bool>>,
    &'a mut VisualTestContext,
);

fn open_with(cx: &mut TestAppContext) -> Opened<'_> {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (moved, picked) = (Log::default(), Rc::<RefCell<Vec<usize>>>::default());
    let dropped = Rc::new(Cell::new(false));
    let (m, p, d) = (Rc::clone(&moved), Rc::clone(&picked), Rc::clone(&dropped));
    let (_, cx) = cx.add_window_view(move |_, _| Lists {
        moved: m,
        picked: p,
        dropped: d,
    });
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.run_until_parked();
    (moved, picked, dropped, cx)
}

/// One frame `ms` after the last: the clock, the frame callbacks, the renders.
fn frame(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..90 {
        frame(cx, 16);
    }
}

fn bounds(cx: &mut VisualTestContext, list: &str, i: usize) -> Bounds<Pixels> {
    let selector: &'static str = Box::leak(format!("reorder-{list}-{i}").into_boxed_str());
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

/// Drags from the middle of `from` to the middle of `to`.
fn drag(cx: &mut VisualTestContext, from: Bounds<Pixels>, to: Bounds<Pixels>) {
    let (start, end) = (from.center(), to.center());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        start + point(px(0.), px(6.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_row_dropped_on_another_moves_there(cx: &mut TestAppContext) {
    let (moved, picked, cx) = open(cx);
    let (first, second) = (bounds(cx, "roles", 0), bounds(cx, "roles", 1));
    drag(cx, second, first);
    assert_eq!(*picked.borrow(), [1]);
    assert_eq!(*moved.borrow(), [(1, 0)]);
}

#[gpui::test]
fn a_row_that_cant_move_stays_and_others_lists_dont_land(cx: &mut TestAppContext) {
    let (moved, picked, cx) = open(cx);
    let (first, locked) = (bounds(cx, "roles", 0), bounds(cx, "roles", 2));
    drag(cx, locked, first);
    assert!(picked.borrow().is_empty(), "never picked up");
    let other = bounds(cx, "other", 0);
    drag(cx, other, first);
    assert_eq!(*picked.borrow(), [0], "picked up in its own list");
    assert!(moved.borrow().is_empty(), "{:?}", moved.borrow());
}

#[gpui::test]
fn the_gap_opens_on_a_spring_and_closes_when_the_pointer_leaves(cx: &mut TestAppContext) {
    let (moved, _, cx) = open(cx);
    let gap = cx.update(|_, cx| cx.theme().size.row_line);
    let (first, second) = (bounds(cx, "roles", 0), bounds(cx, "roles", 1));
    let row = first.size.height;
    let start = second.center();
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        start + point(px(0.), px(6.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.simulate_mouse_move(first.center(), Some(MouseButton::Left), Modifiers::none());
    frame(cx, 16);
    frame(cx, 16);
    let opening = bounds(cx, "roles", 0).size.height;
    assert!(
        opening > row && opening < row + gap,
        "on its way, not at once: {opening:?} of {row:?} + {gap:?}"
    );
    settle(cx);
    let open = bounds(cx, "roles", 0);
    assert!(
        (open.size.height - (row + gap)).abs() < px(0.5),
        "a row high: {open:?}"
    );
    assert!(
        bounds(cx, "roles", 1).top() >= open.bottom() - px(0.5),
        "the rows after it moved down"
    );

    // Off the list: the gap closes back.
    let away = point(px(700.), px(500.));
    cx.simulate_mouse_move(away, Some(MouseButton::Left), Modifiers::none());
    frame(cx, 16);
    frame(cx, 16);
    let closing = bounds(cx, "roles", 0).size.height;
    assert!(closing > row && closing < row + gap, "closing: {closing:?}");
    settle(cx);
    let shut = bounds(cx, "roles", 0).size.height;
    assert!((shut - row).abs() < px(0.5), "shut: {shut:?}");
    cx.simulate_mouse_up(away, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(moved.borrow().is_empty(), "dropped outside: no move");
}

/// The drop tint (`tint`'s colour at any strength) drawn exactly over row `i` of "roles", if
/// any.
fn tinted(cx: &mut VisualTestContext, i: usize, tint: gpui::Hsla) -> Option<gpui::Hsla> {
    let b = bounds(cx, "roles", i);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .filter(|q| {
                let q = &q.bounds;
                (q.origin.x.0 - f32::from(b.origin.x) * scale).abs() < 0.5
                    && (q.origin.y.0 - f32::from(b.origin.y) * scale).abs() < 0.5
                    && (q.size.width.0 - f32::from(b.size.width) * scale).abs() < 0.5
                    && (q.size.height.0 - f32::from(b.size.height) * scale).abs() < 0.5
            })
            .filter_map(|q| q.background.as_solid())
            .find(|c| {
                c.a > 0.0
                    && (c.h - tint.h).abs() < 1e-3
                    && (c.s - tint.s).abs() < 1e-3
                    && (c.l - tint.l).abs() < 1e-3
            })
    })
}

#[gpui::test]
fn the_dropped_row_shows_the_drop_tint_and_it_settles(cx: &mut TestAppContext) {
    let (_, _, dropped, cx) = open_with(cx);
    let tint = cx.update(|_, cx| cx.theme().colors.accent_subtle);
    assert_eq!(tinted(cx, 0, tint), None, "no tint at rest");
    dropped.set(true);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    frame(cx, 16);
    let shown = tinted(cx, 0, tint).expect("the drop tint shows");
    assert!(shown.a <= tint.a, "accent-subtle at most: {shown:?}");
    settle(cx);
    assert_eq!(
        tinted(cx, 0, tint),
        None,
        "settled back to the resting fill"
    );
    // Still marked: it doesn't play again.
    frame(cx, 16);
    assert_eq!(tinted(cx, 0, tint), None, "plays once");
}
