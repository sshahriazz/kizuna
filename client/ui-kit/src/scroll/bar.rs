//! The bar itself (docs/04 §9.5 Scrollbar): drawn and handled at paint time from the current
//! scroll state, so it never lags a frame behind the content. The paint-time logic is v1's;
//! the look is v2's tokens, read from `cx.theme()` while painting.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, HitboxBehavior, IntoElement, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderOnce, ScrollHandle, Styled,
    Window, canvas, fill, point, px, size,
};

use super::source::{Sideways, Source};
use super::thumb::{Thumb, Track};
use crate::ActiveTheme as _;

/// A drag in progress: where the pointer and the thumb's start were, along the bar.
#[derive(Debug, Clone, Copy)]
struct Drag {
    pointer: Pixels,
    thumb_top: f32,
}

/// The bar's own state across frames: a drag in progress.
#[derive(Default)]
struct BarState {
    drag: Rc<Cell<Option<Drag>>>,
}

/// Which way a bar runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Down the right edge (a pane that scrolls down).
    Down,
    /// Along the bottom edge (a wide table that scrolls sideways).
    Across,
}

impl Way {
    /// `p`'s distance along the bar from `bounds`' start.
    fn along(self, p: Point<Pixels>, bounds: Bounds<Pixels>) -> Pixels {
        match self {
            Self::Down => p.y - bounds.top(),
            Self::Across => p.x - bounds.left(),
        }
    }

    const fn of(self, p: Point<Pixels>) -> Pixels {
        match self {
            Self::Down => p.y,
            Self::Across => p.x,
        }
    }
}

/// The scrollbar for a scroll area, overlaid on the right edge of its parent (or, scrolling
/// sideways, its bottom edge).
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    source: Rc<dyn Source>,
    way: Way,
    on_move: Option<Rc<dyn Fn()>>,
}

/// The bar for a pane that `track_scroll`s `handle`. Place it as the last child of a
/// `relative()` box that holds the pane.
#[must_use]
pub fn scrollbar(id: impl Into<ElementId>, handle: &ScrollHandle) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Rc::new(handle.clone()),
        way: Way::Down,
        on_move: None,
    }
}

/// The sideways bar for a pane that `track_scroll`s `handle` and scrolls on x (a wide table:
/// docs/04 §5.1 lets only code blocks, wide tables and images scroll sideways). It runs along
/// the bottom edge of the `relative()` box that holds the pane.
#[must_use]
pub fn sideways_scrollbar(id: impl Into<ElementId>, handle: &ScrollHandle) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source: Rc::new(Sideways(handle.clone())),
        way: Way::Across,
        on_move: None,
    }
}

/// The sideways bar for a view that keeps its own sideways scroll (the data table's).
pub(crate) fn sideways_bar_for(id: impl Into<ElementId>, source: Rc<dyn Source>) -> Scrollbar {
    Scrollbar {
        id: id.into(),
        source,
        way: Way::Across,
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
        way: Way::Down,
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
            viewport: f32::from(source.viewport(cx)),
            max: f32::from(source.max(cx)),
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
        let (source, way) = (self.source, self.way);
        let on_move = self.on_move;
        let measured = source.clone();
        let bar = canvas(
            // The wheel goes through to the pane under the bar; every other pointer event
            // stops here, but only while there is something to scroll: with no thumb, what is
            // under the bar (a table's last row) keeps the pointer.
            move |bounds, window, cx| {
                let track = Scrollbar::track(&*measured, cx);
                track
                    .thumb(f32::from(measured.scrolled(cx)))
                    .map(|_| window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll))
            },
            move |bounds, hitbox, window, cx| {
                let Some(hitbox) = hitbox else {
                    return;
                };
                let track = Scrollbar::track(&*source, cx);
                let Some(thumb) = track.thumb(f32::from(source.scrolled(cx))) else {
                    return;
                };
                let hot = drag.get().is_some() || hitbox.is_hovered(window);
                paint_thumb(bounds, thumb, way, hot, window, cx);

                let set = {
                    let source = source.clone();
                    let on_move = on_move.clone();
                    move |top: f32, window: &mut Window, cx: &mut App| {
                        source.scroll_to(px(track.scrolled_for(top)), cx);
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
                        let at = f32::from(way.along(e.position, bounds));
                        // A press on the track jumps there (the thumb centred on it).
                        let start = if thumb.contains(at) {
                            thumb.top
                        } else {
                            let jumped = track.jumped_top(at);
                            set(jumped, window, cx);
                            jumped
                        };
                        drag.set(Some(Drag {
                            pointer: way.of(e.position),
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
                        let moved = f32::from(way.of(e.position) - d.pointer);
                        set(d.thumb_top + moved, window, cx);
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
        .bottom_0()
        .right_0();
        match way {
            Way::Down => bar.top_0().w(width),
            Way::Across => bar.left_0().h(width),
        }
    }
}

/// The thumb (§9.5): `size-scrollbar` thick (thicker while hovered or dragged), `space-0-5` in
/// from the edge, fully round; `border-strong` at rest, `text-muted` while hot.
fn paint_thumb(
    bounds: Bounds<Pixels>,
    thumb: Thumb,
    way: Way,
    hot: bool,
    window: &mut Window,
    cx: &App,
) {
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
    let quad = match way {
        Way::Down => Bounds::new(
            point(
                bounds.right() - width - theme.space.s0_5,
                bounds.top() + px(thumb.top),
            ),
            size(width, px(thumb.height)),
        ),
        Way::Across => Bounds::new(
            point(
                bounds.left() + px(thumb.top),
                bounds.bottom() - width - theme.space.s0_5,
            ),
            size(px(thumb.height), width),
        ),
    };
    window.paint_quad(fill(quad, colour).corner_radii(width / 2.));
}
