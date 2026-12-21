//! A hover toolbar drawn over other content (docs/04 §9.1, §9.6), in a headless window: it
//! blocks the pointer from what is under it (nothing there is hovered through it), knows its own
//! hover ([`Toolbar::on_hover`]), and lets the wheel through, so what is under it still
//! scrolls.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext,
    Window, div, point, px, size,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::toolbar::{Toolbar, over_row, toolbar};

/// A scrolling column of tall rows, the second with a hover toolbar over its top edge (over the
/// first row), recording what is hovered.
struct Page {
    scroll: ScrollHandle,
    hovered: Rc<RefCell<Vec<usize>>>,
    on_bar: Rc<Cell<bool>>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = |i: usize| {
            let hovered = Rc::clone(&self.hovered);
            div()
                .id(("row", i))
                .debug_selector(move || format!("row-{i}"))
                .relative()
                .h(px(120.0))
                .w_full()
                .on_hover(move |over, _, _| {
                    let mut h = hovered.borrow_mut();
                    h.retain(|r| *r != i);
                    if *over {
                        h.push(i);
                    }
                })
        };
        let on_bar = Rc::clone(&self.on_bar);
        let bar: Toolbar = toolbar("bar", "Message actions")
            .hover(true)
            .tool(icon_button("tool", Icon::Reply, "Reply"))
            .on_hover(move |over, _, _| on_bar.set(*over));
        div()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(row(0))
            .child(row(1).child(over_row("place", bar, cx).debug_selector(|| "toolbar".into())))
            .children((2..10).map(row))
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(
            Preferences {
                mode: Mode::Light,
                ..Preferences::default()
            },
            cx,
        );
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(|_, _| Page {
        scroll: ScrollHandle::new(),
        hovered: Rc::default(),
        on_bar: Rc::default(),
    });
    cx.simulate_resize(size(px(600.0), px(400.0)));
    cx.run_until_parked();
    (view, cx)
}

fn move_to(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui::test]
fn a_toolbar_over_content_blocks_the_pointer_and_knows_its_hover(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let bar = cx.debug_bounds("toolbar").expect("drawn");
    let above = cx.debug_bounds("row-0").expect("drawn");
    assert!(bar.top() < above.bottom(), "drawn over the row above");

    // On the part over the row above: that row isn't hovered, the toolbar is.
    move_to(point(bar.center().x, bar.top() + px(2.0)), cx);
    let (hovered, on_bar) = view.read_with(cx, |p, _| (p.hovered.borrow().clone(), p.on_bar.get()));
    assert!(on_bar, "the toolbar knows the pointer is on it");
    assert!(
        !hovered.contains(&0),
        "nothing under it is hovered: {hovered:?}"
    );
    assert!(
        !hovered.contains(&1),
        "its own place is under it too: {hovered:?}"
    );

    // Off it: it knows, and what is under the pointer is hovered again.
    move_to(above.center(), cx);
    let (hovered, on_bar) = view.read_with(cx, |p, _| (p.hovered.borrow().clone(), p.on_bar.get()));
    assert!(!on_bar);
    assert_eq!(hovered, [0]);
}

#[gpui::test]
fn the_wheel_over_a_toolbar_scrolls_what_is_under_it(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let bar = cx.debug_bounds("toolbar").expect("drawn");
    let before = view.read_with(cx, |p, _| p.scroll.offset());
    cx.simulate_event(gpui::ScrollEvent {
        position: bar.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-80.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let after = view.read_with(cx, |p, _| p.scroll.offset());
    assert_ne!(before, after, "the page scrolled under the toolbar");
}
