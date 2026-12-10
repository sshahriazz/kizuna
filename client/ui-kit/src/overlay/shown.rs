//! An overlay entering, shown and leaving: v1's `Exit` rebuilt on K4's [`Presence`], with an
//! entrance (docs/04 §7.3 rows 6–12).
//!
//! v1 drew an open overlay at once and, on closing, faded it out, or under reduce motion
//! dropped it at once, so nothing faded. Here the catalogue row says how it enters and leaves,
//! and reduce motion keeps the fade at `duration-reduced` and drops only the movement
//! (§7.2.5), or closes at once where the row says so (a menu, a tooltip).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    App, Div, FocusHandle, InteractiveElement as _, Pixels, Point, Styled as _, WeakFocusHandle,
    Window, div,
};

use super::Kind;
use crate::ActiveTheme as _;
use crate::motion::choreography::{self, Entrance};
use crate::motion::{Phase, Presence, PresenceSample};

/// An overlay's presence, owned by the overlay and shared with its [`super::Slot`] (clones
/// share it). It is open from the start, so its first render enters.
///
/// Closing ([`Self::close`]) is at once for everything that asks: the overlay takes no
/// clicks, its controls leave the Tab order ([`Self::handle`]) and focus has gone back. It
/// stays on screen only while its exit fades, then it is gone ([`Self::is_gone`]).
#[derive(Clone)]
pub struct Shown(Rc<Inner>);

struct Inner {
    panel: Presence,
    /// A modal's scrim: it fades in on its own (slower) time, and out with its panel.
    scrim: Presence,
    open: Cell<bool>,
    gone: Cell<bool>,
    /// Drawn on the other side of its trigger last frame (GPUI flipped it): it enters moving
    /// that way.
    flipped: Cell<bool>,
    /// What had focus outside the overlay while it faded.
    outside: RefCell<Option<FocusHandle>>,
    /// Where focus goes if Tab reaches a fading overlay while nothing outside had focus (its
    /// slot's fallback).
    fallback: RefCell<Option<WeakFocusHandle>>,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown")
            .field("open", &self.0.open.get())
            .field("gone", &self.0.gone.get())
            .finish_non_exhaustive()
    }
}

impl Default for Shown {
    fn default() -> Self {
        Self::new()
    }
}

/// Where an overlay is this frame: sampled once per render by [`Shown::stage`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    /// Open: it takes clicks and focus. Closed while it fades out.
    pub open: bool,
    pub panel: PresenceSample,
    /// The scrim of a modal kind.
    pub scrim: Option<PresenceSample>,
    /// How much of the entrance's distance is still to go (zero once shown, while leaving and
    /// under reduce motion): an attached overlay sits this much closer to its trigger.
    pub closer: Pixels,
    /// The same as an offset, for an overlay that isn't attached (a dialog rises).
    pub offset: Point<Pixels>,
}

impl Stage {
    /// Nothing left to draw.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        !self.panel.should_render() && self.scrim.is_none_or(|s| !s.should_render())
    }

    /// The panel's opacity.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        self.panel.opacity()
    }

    /// Open and shown, not moving: for a container whose parts enter and leave on their own
    /// (the toast stack, each toast on its own [`Shown`]).
    #[must_use]
    pub const fn still() -> Self {
        Self {
            open: true,
            panel: PresenceSample {
                phase: Phase::Present,
                progress: 1.0,
                reduced: false,
            },
            scrim: None,
            closer: Pixels::ZERO,
            offset: Point {
                x: Pixels::ZERO,
                y: Pixels::ZERO,
            },
        }
    }
}

impl Shown {
    #[must_use]
    pub fn new() -> Self {
        Self(Rc::new(Inner {
            panel: Presence::new(),
            scrim: Presence::new(),
            open: Cell::new(true),
            gone: Cell::new(false),
            flipped: Cell::new(false),
            outside: RefCell::new(None),
            fallback: RefCell::new(None),
        }))
    }

    /// Open: not closing or gone.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.0.open.get()
    }

    /// Finished leaving: draw nothing.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.0.gone.get()
    }

    /// Closes it; it fades out over its row's exit. Its [`super::Slot`] calls this as the
    /// overlay emits `DismissEvent` (Esc, a click outside), and gives focus back.
    pub(crate) fn close(&self) {
        self.0.open.set(false);
    }

    /// Ends it with no exit (choosing a menu item: the result is the feedback, §7.3 row 10).
    /// Then emit `DismissEvent`, as for any close: its [`super::Slot`] gives focus back.
    pub fn close_now(&self) {
        self.close();
        self.0.panel.hide_now();
        self.0.scrim.hide_now();
        self.0.gone.set(true);
    }

    /// Whether it was drawn on the other side of its trigger last frame ([`super::Layer`]
    /// records it).
    pub(crate) fn flipped(&self) -> bool {
        self.0.flipped.get()
    }

    pub(crate) fn set_flipped(&self, flipped: bool) {
        self.0.flipped.set(flipped);
    }

    /// `handle` for one of the overlay's own controls: out of the Tab order once it closes.
    #[must_use]
    pub fn handle(&self, handle: &FocusHandle) -> FocusHandle {
        tab_stop_unless(handle, !self.is_open())
    }

    /// Where focus goes if Tab reaches it while it fades and nothing outside had focus.
    pub(crate) fn set_fallback(&self, fallback: &WeakFocusHandle) {
        *self.0.fallback.borrow_mut() = Some(fallback.clone());
    }

    /// Samples the overlay for this render, `kind` entering and leaving by `entrance` (its
    /// catalogue row). Asks for the next frame, in the view rendering it, only while it moves.
    /// Call it in the overlay's own view, so only that small view redraws (cost: Leaf).
    pub fn stage(
        &self,
        kind: Kind,
        entrance: &Entrance,
        window: &mut Window,
        cx: &mut App,
    ) -> Stage {
        let open = self.is_open();
        let panel = self.0.panel.sample(open, &entrance.presence, window, cx);
        let scrim = kind.is_modal().then(|| {
            let scrim = choreography::modal_scrim(&cx.theme().motion, entrance);
            self.0.scrim.sample(open, &scrim.presence, window, cx)
        });
        let (closer, offset) = match entrance.travel {
            Some(travel) => (
                panel.entering_offset(travel.distance),
                travel.offset(&panel),
            ),
            None => (Pixels::ZERO, Point::default()),
        };
        let stage = Stage {
            open,
            panel,
            scrim,
            closer,
            offset,
        };
        if !open && stage.is_gone() {
            self.0.gone.set(true);
        }
        stage
    }

    /// For an overlay whose controls are not its own (a popover's content: they can't take
    /// [`Self::handle`]): if Tab reaches them while it fades, it is gone at once and focus
    /// goes back to where it was (or to its slot's fallback if nothing had focus).
    /// [`super::Layer`] calls it for its container.
    pub fn keep_focus_out(&self, inside: &FocusHandle, window: &mut Window, cx: &mut App) {
        if self.is_open() || self.is_gone() {
            return;
        }
        if inside.contains_focused(window, cx) {
            self.close_now();
            let back = self.0.outside.borrow_mut().take().or_else(|| {
                let fallback = self.0.fallback.borrow();
                fallback.as_ref().and_then(WeakFocusHandle::upgrade)
            });
            if let Some(back) = back {
                window.focus(&back, cx);
            }
        } else {
            *self.0.outside.borrow_mut() = window.focused(cx);
        }
    }

    /// Laid over a leaving overlay's panel: the pointer can't press anything in it, or behind
    /// it, while it fades, but the wheel scrolls what is behind (§11.2). The panel needs
    /// `relative()`.
    #[must_use]
    pub fn cover() -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .block_mouse_except_scroll()
    }
}

/// `handle` as drawn on a control: while `leaving`, out of the Tab order (the same focus id,
/// so nothing else about the control changes).
#[must_use]
pub fn tab_stop_unless(handle: &FocusHandle, leaving: bool) -> FocusHandle {
    let handle = handle.clone();
    if leaving {
        handle.tab_stop(false)
    } else {
        handle
    }
}
