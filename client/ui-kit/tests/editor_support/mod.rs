//! Small fixture windows for the editor's tests (moved from v1's editor and Gallery tests):
//! an editor alone in a window, the composer inside a scrolling page, and a form ([`form`]);
//! helpers for its menus, lists, toolbar and link dialog ([`menus`]).

#![allow(dead_code)]

pub mod form;
pub mod menus;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, DispatchPhase, Entity, InteractiveElement as _, IntoElement,
    Modifiers, ParentElement as _, Pixels, Point, Render, ScrollDelta, ScrollEvent, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, TouchPhase, VisualTestContext,
    Window, canvas, div, point, px, size,
};
use kizuna_ui_kit::TextEditor;
use kizuna_ui_kit::theme::Preferences;

pub const MAC: bool = cfg!(target_os = "macos");

/// Opens `make` alone in a window, with the kit set up and the editor focused.
pub fn open(
    cx: &mut TestAppContext,
    make: fn(&mut Context<TextEditor>) -> TextEditor,
) -> (Entity<TextEditor>, &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (view, cx) = cx.add_window_view(|_, cx| make(cx));
    focus(&view, cx);
    (view, cx)
}

pub fn rich(cx: &mut Context<TextEditor>) -> TextEditor {
    TextEditor::rich("Message", cx)
}

pub fn focus(view: &Entity<TextEditor>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus(&view.read(cx).focus_handle().clone(), cx));
    cx.run_until_parked();
}

pub fn focused(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).focus_handle().is_focused(window))
}

/// The document as markdown (the model's debug form).
pub fn debug(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| view.read(cx).editor().debug_text())
}

pub fn plain(view: &Entity<TextEditor>, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| view.read(cx).editor().plain_text())
}

/// The composer inside a scrolling page.
pub struct Page {
    pub editor: Entity<TextEditor>,
    pub scroll: ScrollHandle,
    /// Scroll events that reached the page, whatever the hit test says.
    pub seen: Rc<Cell<usize>>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let seen = Rc::clone(&self.seen);
        div()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, (), window, _| {
                        let seen = Rc::clone(&seen);
                        window.on_mouse_event(move |_: &ScrollEvent, phase, _, _| {
                            if phase == DispatchPhase::Bubble {
                                seen.set(seen.get() + 1);
                            }
                        });
                    },
                )
                .size_0(),
            )
            .child(div().h(px(150.0)))
            .child(self.editor.clone())
            .child(div().h(px(3000.0)))
    }
}

/// Opens the rich editor inside a page in an 800-wide window `height` tall, focused.
pub fn open_page(
    cx: &mut TestAppContext,
    height: f32,
) -> (Entity<Page>, Entity<TextEditor>, &mut VisualTestContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    let (page, cx) = cx.add_window_view(|_, cx| Page {
        editor: cx.new(rich),
        scroll: ScrollHandle::new(),
        seen: Rc::default(),
    });
    cx.simulate_resize(size(px(800.0), px(height)));
    let view = page.read_with(cx, |p, _| p.editor.clone());
    focus(&view, cx);
    (page, view, cx)
}

/// A wheel turn at `at`, `dy` pixels.
pub fn wheel(cx: &mut VisualTestContext, at: Point<Pixels>, dy: f32) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
        ..Default::default()
    });
}

/// A trackpad swipe at `at`: started, moved `n` times, ended.
pub fn swipe(cx: &mut VisualTestContext, at: Point<Pixels>, dy: f32, n: usize) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    let phases = std::iter::once(TouchPhase::Started)
        .chain(std::iter::repeat_n(TouchPhase::Moved, n))
        .chain(std::iter::once(TouchPhase::Ended));
    for phase in phases {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            touch_phase: phase,
            ..Default::default()
        });
    }
    cx.run_until_parked();
}
