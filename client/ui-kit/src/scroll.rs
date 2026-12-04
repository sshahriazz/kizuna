//! Scroll areas (§9): GPUI draws no scrollbar, so a pane that scrolls gets
//! one from here: a 6-px `border.strong` thumb on the right edge (8 px and
//! `text.muted` while hovered or dragged), shown only when the content is
//! taller than the pane. Drag the thumb, or press the track to jump there.
//!
//! Place [`scrollbar`] as the last child of a `relative()` box that holds
//! the scrolling element (which `track_scroll`s the same handle), or
//! [`list_scrollbar`] over a GPUI `list` (the [`crate::virtual_list`]). It
//! is drawn and handled at paint time from the current scroll state, so it
//! never lags a frame behind the content. Keyboard and screen-reader users
//! scroll by moving focus, as everywhere else; the bar is pointer-only.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, HitboxBehavior, InteractiveElement, IntoElement,
    ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, RenderOnce,
    ScrollEvent, ScrollHandle, Styled, Window, canvas, fill, point, px, size,
};

use crate::theme::ActiveTheme;

/// Keeps the wheel inside a scroller that sits inside another one (a list in
/// a dialog): GPUI hands a wheel event to every scroller under the pointer,
/// so without this the dialog scrolls along with its list. Like CSS
/// `overscroll-behavior: contain`, it holds the wheel even at the list's
/// ends; a list too short to scroll lets it through to the outer scroller.
/// Pass the handle the element `track_scroll`s.
pub trait ContainScroll: InteractiveElement + Sized {
    #[must_use]
    fn contain_scroll(self, handle: &ScrollHandle) -> Self {
        let handle = handle.clone();
        // GPUI runs the element's own scroll before this listener, so the
        // list still moves; only its ancestors don't.
        self.on_scroll(move |_, _, cx| {
            let max = handle.max_offset();
            if max.y > px(0.5) || max.x > px(0.5) {
                cx.stop_propagation();
            }
        })
    }
}

impl<E: InteractiveElement> ContainScroll for E {}

/// Width of the bar's hit area (rows keep clear of it).
pub const TRACK: f32 = 12.0;
/// Thumb width at rest and while hovered or dragged.
const THIN: f32 = 6.0;
const THICK: f32 = 8.0;
/// Gap between the thumb and the edge.
const MARGIN: f32 = 2.0;
/// Shortest thumb.
const MIN_THUMB: f32 = 32.0;

/// Where the thumb is: `(top, height)` from the track's top, for a pane
/// `viewport` tall that can scroll `max` further and is scrolled `scrolled`
/// (≥ 0) down. `None` when nothing overflows.
#[must_use]
pub fn thumb(viewport: f32, max: f32, scrolled: f32) -> Option<(f32, f32)> {
    if max <= 0.5 || viewport <= 0.0 {
        return None;
    }
    let height = (viewport * viewport / (viewport + max))
        .max(MIN_THUMB)
        .min(viewport);
    let travel = viewport - height;
    let top = (scrolled.clamp(0.0, max) / max) * travel;
    Some((top, height))
}

/// The scroll distance that puts the thumb's top at `top` (the inverse of
/// [`thumb`]).
#[must_use]
pub fn scrolled_for(viewport: f32, max: f32, top: f32) -> f32 {
    let Some((_, height)) = thumb(viewport, max, 0.0) else {
        return 0.0;
    };
    let travel = viewport - height;
    if travel <= 0.0 {
        return 0.0;
    }
    (top.clamp(0.0, travel) / travel) * max
}

/// A drag in progress: where the pointer and the thumb's top started.
#[derive(Clone, Copy)]
struct Drag {
    pointer_y: Pixels,
    thumb_top: f32,
}

#[derive(Default)]
struct BarState {
    drag: Rc<Cell<Option<Drag>>>,
}

/// What a bar scrolls: distances in px, `scrolled` counted down from the top.
trait Source {
    fn viewport(&self) -> f32;
    fn max(&self) -> f32;
    fn scrolled(&self) -> f32;
    fn scroll_to(&self, y: f32);
    /// A thumb drag starts (`true`) or ends.
    fn dragging(&self, _: bool) {}
}

impl Source for ScrollHandle {
    fn viewport(&self) -> f32 {
        f32::from(self.bounds().size.height)
    }
    fn max(&self) -> f32 {
        f32::from(self.max_offset().y)
    }
    fn scrolled(&self) -> f32 {
        -f32::from(self.offset().y)
    }
    fn scroll_to(&self, y: f32) {
        self.set_offset(point(self.offset().x, px(-y)));
    }
}

impl Source for ListState {
    fn viewport(&self) -> f32 {
        f32::from(self.viewport_bounds().size.height)
    }
    fn max(&self) -> f32 {
        f32::from(self.max_offset_for_scrollbar().y)
    }
    fn scrolled(&self) -> f32 {
        -f32::from(self.scroll_px_offset_for_scrollbar().y)
    }
    fn scroll_to(&self, y: f32) {
        self.set_offset_from_scrollbar(point(px(0.0), px(-y)));
    }
    fn dragging(&self, started: bool) {
        // The list keeps its height steady while the thumb is held, though
        // rows coming into view get measured.
        if started {
            self.scrollbar_drag_started();
        } else {
            self.scrollbar_drag_ended();
        }
    }
}

/// The scrollbar for a scroll area, overlaid on the right edge of its parent.
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    source: Rc<dyn Source>,
}

/// The bar for a pane that `track_scroll`s `handle`.
#[must_use]
pub fn scrollbar(id: impl Into<ElementId>, handle: &ScrollHandle) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Rc::new(handle.clone()),
    }
}

/// The bar for a GPUI `list`. Rows it has not laid out yet count as no
/// height, so the thumb settles as the reader scrolls (as in every chat app
/// with lazy history).
#[must_use]
pub fn list_scrollbar(id: impl Into<ElementId>, state: &ListState) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Rc::new(state.clone()),
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors;
        let drag = window
            .use_keyed_state(self.id, cx, |_, _| BarState::default())
            .read(cx)
            .drag
            .clone();
        let handle = self.source;
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::BlockMouse),
            move |bounds, hitbox, window, _| {
                let viewport = handle.viewport();
                let max = handle.max();
                let scrolled = handle.scrolled();
                let Some((top, height)) = thumb(viewport, max, scrolled) else {
                    return;
                };
                let hot = drag.get().is_some() || hitbox.is_hovered(window);
                let width = if hot { THICK } else { THIN };
                let quad = Bounds::new(
                    point(bounds.right() - px(width + MARGIN), bounds.top() + px(top)),
                    size(px(width), px(height)),
                );
                window.paint_quad(
                    fill(quad, if hot { c.text_muted } else { c.border_strong })
                        .corner_radii(px(width / 2.0)),
                );

                let set = {
                    let handle = handle.clone();
                    move |new_top: f32, window: &mut Window| {
                        handle.scroll_to(scrolled_for(viewport, max, new_top));
                        window.refresh();
                    }
                };
                window.on_mouse_event({
                    let (drag, hitbox, set) = (drag.clone(), hitbox.clone(), set.clone());
                    let handle = handle.clone();
                    move |e: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || e.button != MouseButton::Left
                            || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        handle.dragging(true);
                        let y = e.position.y - bounds.top();
                        let on_thumb = (top..top + height).contains(&f32::from(y));
                        // A press on the track jumps there (thumb centred).
                        let start = if on_thumb {
                            top
                        } else {
                            let jumped = f32::from(y) - height / 2.0;
                            set(jumped, window);
                            jumped.clamp(0.0, viewport - height)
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
                    let (drag, handle) = (drag.clone(), handle.clone());
                    move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let Some(d) = drag.get() else {
                            return;
                        };
                        if e.pressed_button != Some(MouseButton::Left) {
                            drag.set(None);
                            handle.dragging(false);
                            window.refresh();
                            return;
                        }
                        set(d.thumb_top + f32::from(e.position.y - d.pointer_y), window);
                        cx.stop_propagation();
                    }
                });
                // The wheel over the bar scrolls the pane, as over the content.
                window.on_mouse_event({
                    let (handle, hitbox) = (handle.clone(), hitbox.clone());
                    move |e: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                            return;
                        }
                        let delta = f32::from(e.delta.pixel_delta(px(20.0)).y);
                        handle.scroll_to((handle.scrolled() - delta).clamp(0.0, handle.max()));
                        window.refresh();
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let drag = drag.clone();
                    move |_: &MouseUpEvent, phase, window, _| {
                        if phase == DispatchPhase::Capture && drag.take().is_some() {
                            handle.dragging(false);
                            window.refresh();
                        }
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(px(TRACK))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_shows_how_much_is_visible_and_where() {
        assert_eq!(thumb(400.0, 0.0, 0.0), None, "nothing to scroll");
        // Half the content visible: half-height thumb.
        assert_eq!(thumb(400.0, 400.0, 0.0), Some((0.0, 200.0)));
        assert_eq!(thumb(400.0, 400.0, 400.0), Some((200.0, 200.0)));
        assert_eq!(thumb(400.0, 400.0, 200.0), Some((100.0, 200.0)));
        // Very long content: the thumb keeps a usable size.
        let (_, h) = thumb(400.0, 100_000.0, 0.0).expect("overflows");
        assert!((h - MIN_THUMB).abs() < f32::EPSILON);
        // Dragging the thumb back maps to the same scroll.
        assert!((scrolled_for(400.0, 400.0, 100.0) - 200.0).abs() < 1e-3);
        assert!(
            (scrolled_for(400.0, 400.0, 900.0) - 400.0).abs() < 1e-3,
            "clamped"
        );
    }
}
