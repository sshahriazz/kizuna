//! The scrollbar in a headless window (moved from v1's Gallery onto a small fixture): dragging
//! the thumb scrolls the pane, a press on the track jumps there, the wheel over the bar still
//! scrolls the pane, and the bar never takes focus. A pane that doesn't overflow shows none.

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::scroll::{IntoView, Track, scrollbar};
use kizuna_ui_kit::theme::Preferences;

struct Pane {
    root: FocusHandle,
    handle: ScrollHandle,
    lines: usize,
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let lines = (0..self.lines).map(|n| {
            div()
                .h(px(20.0))
                .child(SharedString::from(format!("Line {n}")))
        });
        div().track_focus(&self.root).size_full().child(
            div()
                .id("frame")
                .debug_selector(|| "frame".into())
                .relative()
                .w(px(300.0))
                .h(px(400.0))
                .child(
                    div()
                        .id("pane")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.handle)
                        .children(lines),
                )
                .child(scrollbar("bar", &self.handle)),
        )
    }
}

fn open(cx: &mut TestAppContext, lines: usize) -> (gpui::Entity<Pane>, &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let root = cx.focus_handle();
        focus::name(&root, "root", cx);
        window.focus(&root, cx);
        Pane {
            root,
            handle: ScrollHandle::new(),
            lines,
        }
    });
    cx.simulate_resize(size(px(800.0), px(600.0)));
    cx.run_until_parked();
    (view, cx)
}

fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

#[gpui::test]
fn the_scrollbar_drags_jumps_and_takes_the_wheel(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, 200);
    let handle = view.read_with(cx, |p, _| p.handle.clone());
    let bounds = cx.debug_bounds("frame").expect("drawn");
    let track = Track {
        viewport: f32::from(handle.bounds().size.height),
        max: f32::from(handle.max_offset().y),
        min_thumb: cx.update(|_, cx| f32::from(cx.theme().space.s8)),
    };
    let scrolled = || -f32::from(handle.offset().y);
    let thumb = track.thumb(0.0).expect("the pane overflows");
    let x = bounds.right() - px(5.0);
    let on_thumb = point(x, bounds.top() + px(thumb.top + thumb.height / 2.0));

    // Drag the thumb down 100 px: the pane follows.
    cx.simulate_mouse_move(on_thumb, None, Modifiers::none());
    cx.simulate_mouse_down(on_thumb, MouseButton::Left, Modifiers::none());
    let to = point(x, on_thumb.y + px(100.0));
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let expected = track.scrolled_for(100.0);
    assert!(
        (scrolled() - expected).abs() < 1.0,
        "{} vs {expected}",
        scrolled()
    );

    // A press near the bottom of the track jumps (almost) to the end.
    let near_end = point(x, bounds.bottom() - px(4.0));
    cx.simulate_mouse_move(near_end, None, Modifiers::none());
    cx.simulate_mouse_down(near_end, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(near_end, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(
        scrolled() > track.max * 0.95,
        "jumped to {} of {}",
        scrolled(),
        track.max
    );

    // The wheel over the bar scrolls the pane too.
    let before = scrolled();
    cx.simulate_event(gpui::ScrollEvent {
        position: near_end,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(300.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(scrolled() < before - 200.0, "{before} → {}", scrolled());
    assert_eq!(focused(cx), "root", "the bar never takes focus");
}

#[gpui::test]
fn a_pane_that_fits_shows_no_bar_and_ignores_presses_there(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, 5);
    let handle = view.read_with(cx, |p, _| p.handle.clone());
    let bounds = cx.debug_bounds("frame").expect("drawn");
    let edge = point(bounds.right() - px(5.0), bounds.bottom() - px(4.0));
    cx.simulate_mouse_move(edge, None, Modifiers::none());
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(edge, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(handle.offset().y, px(0.0));
    assert_eq!(focused(cx), "root");
}

/// Rows under a heading each ten, deep in one scroller, the keyboard's row among them.
struct Grouped {
    at: usize,
    into_view: IntoView,
}

impl Render for Grouped {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let groups = (0..4).map(|g| {
            let rows = (0..10).map(|r| {
                let index = g * 10 + r;
                let row = div()
                    .h(px(20.0))
                    .debug_selector(move || format!("row-{index}"))
                    .child(SharedString::from(format!("Row {index}")));
                self.into_view.row(index == self.at, row)
            });
            div().child(div().h(px(30.0)).child("Group")).children(rows)
        });
        let list = div().children(groups);
        div()
            .id("grouped")
            .w(px(300.0))
            .h(px(200.0))
            .overflow_y_scroll()
            .track_scroll(self.into_view.handle())
            .child(list)
    }
}

#[gpui::test]
fn the_keyboards_row_deep_in_a_scroller_is_kept_in_sight(cx: &mut TestAppContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (view, cx) = cx.add_window_view(|_, _| Grouped {
        at: 0,
        into_view: IntoView::of(&ScrollHandle::new()),
    });
    cx.run_until_parked();
    let go = |to: usize, cx: &mut VisualTestContext| {
        view.update(cx, |v, cx| {
            v.at = to;
            v.into_view.moved_to(to);
            cx.notify();
        });
        cx.run_until_parked();
        let scroll = view.read_with(cx, |v, _| v.into_view.handle().clone());
        scroll.offset().y
    };
    assert_eq!(go(5, cx), px(0.0), "in sight already");
    // Row 25 ends at 3 headings and 26 rows down: 610; the pane shows 200.
    assert_eq!(go(25, cx), px(-410.0), "its bottom at the pane's");
    assert_eq!(go(24, cx), px(-410.0), "in sight: stays");
    // Row 10 starts at 2 headings and 10 rows down: 260.
    assert_eq!(go(10, cx), px(-260.0), "its top at the pane's");
    assert_eq!(go(0, cx), px(0.0), "the first brings its heading too");
    // Drawn again without a move, the wheel's place is kept.
    view.update(cx, |v, cx| {
        v.into_view.handle().set_offset(point(px(0.0), px(-300.0)));
        cx.notify();
    });
    cx.run_until_parked();
    let at = view.read_with(cx, |v, _| v.into_view.handle().offset().y);
    assert_eq!(at, px(-300.0));
}
