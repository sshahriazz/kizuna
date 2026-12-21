//! Reordering by dragging (docs/04 §9.4 *Reordering*, §7.3 rows 64–67), in a headless window:
//! a row dragged onto another calls back with both places; a row that can't move can't be
//! picked up; a row from another list doesn't land; the picked-up row is told.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Bounds, Context, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::list_item::{list_item, reorder};
use kizuna_ui_kit::theme::Preferences;

type Log = Rc<RefCell<Vec<(usize, usize)>>>;

struct Lists {
    moved: Log,
    picked: Rc<RefCell<Vec<usize>>>,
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
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (moved, picked) = (Log::default(), Rc::<RefCell<Vec<usize>>>::default());
    let (m, p) = (Rc::clone(&moved), Rc::clone(&picked));
    let (_, cx) = cx.add_window_view(move |_, _| Lists {
        moved: m,
        picked: p,
    });
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.run_until_parked();
    (moved, picked, cx)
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
