//! The bar itself (docs/04 §9.5 Scrollbar): drawn and handled at paint time from the current
//! scroll state, so it never lags a frame behind the content. The paint-time logic is v1's;
//! the look is v2's tokens, read from `cx.theme()` while painting.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, HitboxBehavior, IntoElement, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, RenderOnce, ScrollHandle, Styled, Window,
    canvas, fill, point, px, size,
};

use super::source::Source;
use super::thumb::{Thumb, Track};
use crate::ActiveTheme as _;

/// A drag in progress: where the pointer and the thumb's top started.
#[derive(Debug, Clone, Copy)]
struct Drag {
    pointer_y: Pixels,
    thumb_top: f32,
}

/// The bar's own state across frames: a drag in progress.
#[derive(Default)]
struct BarState {
    drag: Rc<Cell<Option<Drag>>>,
}

/// The scrollbar for a scroll area, overlaid on the right edge of its parent.
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    source: Rc<dyn Source>,
    on_move: Option<Rc<dyn Fn()>>,
}

/// The bar for a pane that `track_scroll`s `handle`. Place it as the last child of a
/// `relative()` box that holds the pane.
#[must_use]
pub fn scrollbar(id: impl Into<ElementId>, handle: &ScrollHandle) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Rc::new(handle.clone()),
        on_move: None,
    }
}

/// The bar for a GPUI `list` (the [`crate::virtual_list`] has its own). Rows not laid out yet
/// count at their height estimate, so the thumb is near right before they are measured and
/// settles as the reader scrolls.
#[must_use]
pub fn list_scrollbar(id: impl Into<ElementId>, state: &ListState) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Rc::new(state.clone()),
        on_move: None,
    }
}

impl Scrollbar {
    /// Called each time the bar moves the scroll (a drag, a press on the track), before the
    /// next frame: an owner that moves the scroll itself (a glide) stops for the reader.
    #[must_use]
    pub fn on_move(mut self, f: impl Fn() + 'static) -> Self {
        self.on_move = Some(Rc::new(f));
        self
    }

    fn track(source: &dyn Source, cx: &App) -> Track {
        Track {
            viewport: f32::from(source.viewport()),
            max: f32::from(source.max()),
            min_thumb: f32::from(cx.theme().space.s8),
        }
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let width = cx.theme().size.scrollbar.track;
        let drag = window
            .use_keyed_state(self.id, cx, |_, _| BarState::default())
            .read(cx)
            .drag
            .clone();
        let source = self.source;
        let on_move = self.on_move;
        canvas(
            // The wheel goes through to the pane under the bar; every other pointer event
            // stops here.
            |bounds, window, _| {
                window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll)
            },
            move |bounds, hitbox, window, cx| {
                let track = Scrollbar::track(&*source, cx);
                let Some(thumb) = track.thumb(f32::from(source.scrolled())) else {
                    return;
                };
                let hot = drag.get().is_some() || hitbox.is_hovered(window);
                paint_thumb(bounds, thumb, hot, window, cx);

                let set = {
                    let source = source.clone();
                    let on_move = on_move.clone();
                    move |top: f32, window: &mut Window| {
                        source.scroll_to(px(track.scrolled_for(top)));
                        if let Some(on_move) = &on_move {
                            on_move();
                        }
                        window.refresh();
                    }
                };
                window.on_mouse_event({
                    let (drag, hitbox, set, source) =
                        (drag.clone(), hitbox.clone(), set.clone(), source.clone());
                    move |e: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || e.button != MouseButton::Left
                            || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        source.dragging(true);
                        let y = f32::from(e.position.y - bounds.top());
                        // A press on the track jumps there (the thumb centred on it).
                        let start = if thumb.contains(y) {
                            thumb.top
                        } else {
                            let jumped = track.jumped_top(y);
                            set(jumped, window);
                            jumped
                        };
                        drag.set(Some(Drag {
                            pointer_y: e.position.y,
                            thumb_top: start,
                        }));
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                });
                window.on_mouse_event({
                    let (drag, source) = (drag.clone(), source.clone());
                    move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let Some(d) = drag.get() else {
                            return;
                        };
                        if e.pressed_button != Some(MouseButton::Left) {
                            drag.set(None);
                            source.dragging(false);
                            window.refresh();
                            return;
                        }
                        set(d.thumb_top + f32::from(e.position.y - d.pointer_y), window);
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                    if phase == DispatchPhase::Capture && drag.take().is_some() {
                        source.dragging(false);
                        window.refresh();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(width)
    }
}

/// The thumb (§9.5): `size-scrollbar` wide (wider while hovered or dragged), `space-0-5` in
/// from the right edge, fully round; `border-strong` at rest, `text-muted` while hot.
fn paint_thumb(bounds: Bounds<Pixels>, thumb: Thumb, hot: bool, window: &mut Window, cx: &App) {
    let theme = cx.theme();
    let sizes = theme.size.scrollbar;
    let width = if hot {
        sizes.thumb_hovered
    } else {
        sizes.thumb
    };
    let colour = if hot {
        theme.colors.text_muted
    } else {
        theme.colors.border_strong
    };
    let quad = Bounds::new(
        point(
            bounds.right() - width - theme.space.s0_5,
            bounds.top() + px(thumb.top),
        ),
        size(width, px(thumb.height)),
    );
    window.paint_quad(fill(quad, colour).corner_radii(width / 2.));
}
