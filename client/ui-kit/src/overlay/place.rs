//! Placement (docs/04 §5 "Overlay and dialog widths", §9.9): an overlay opens next to the
//! control that opened it, `space-1` off, flips to the other side when that fits better, and
//! stays `overlay-window-margin` inside the window. Ported from v1; the gap and the margin are
//! tokens now, and an entering overlay starts its catalogue distance closer to its trigger
//! (§7.3 rows 9–10: it "moves away from its anchor"), which flips with it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, Anchored, App, Bounds, IntoElement, Pixels, Styled as _, anchored, canvas, point,
};

use crate::ActiveTheme as _;
use crate::motion::Toward;

/// Which side of its trigger an overlay opens on (before flipping).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// Below, left edges aligned (dropdowns, popovers).
    Below,
    /// Above, left edges aligned.
    Above,
    /// To the right, top edges aligned (submenus).
    After,
    /// Below, centred (tooltips).
    BelowCentred,
}

impl Side {
    /// The way an overlay opening on this side moves as it enters (away from its trigger);
    /// pass it to the catalogue row (`choreography::popover(m, side.toward())`).
    #[must_use]
    pub const fn toward(self) -> Toward {
        match self {
            Self::Below | Self::BelowCentred => Toward::Down,
            Self::Above => Toward::Up,
            Self::After => Toward::Right,
        }
    }

    /// `(the overlay's corner, the trigger's corner it sits on, the gap's direction)`.
    const fn corners(self) -> (Anchor, Anchor, [f32; 2]) {
        match self {
            Self::Below => (Anchor::TopLeft, Anchor::BottomLeft, [0.0, 1.0]),
            Self::Above => (Anchor::BottomLeft, Anchor::TopLeft, [0.0, -1.0]),
            Self::After => (Anchor::TopLeft, Anchor::TopRight, [1.0, 0.0]),
            Self::BelowCentred => (Anchor::TopCenter, Anchor::BottomCenter, [0.0, 1.0]),
        }
    }
}

/// An `anchored` element next to `trigger` (window coordinates) on `side`, `space-1` off it
/// less `closer` (the entrance's distance still to go, [`super::Stage::closer`]). GPUI flips it
/// to the opposite side, gap and all, when that fits better, and it stays
/// `overlay-window-margin` inside the window.
#[must_use]
pub fn attach(trigger: Bounds<Pixels>, side: Side, closer: Pixels, cx: &App) -> Anchored {
    let theme = cx.theme();
    let gap = theme.space.s1 - closer;
    let (anchor, corner, [x, y]) = side.corners();
    anchored()
        .anchor(anchor)
        .attach(trigger, corner)
        .offset(point(gap * x, gap * y))
        .snap_to_window_with_margin(theme.layout.overlay_window_margin)
}

/// Where a control was drawn last frame (window coordinates), so an overlay can open next to
/// it, from the keyboard too. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct TriggerBounds(Rc<Cell<Bounds<Pixels>>>);

impl TriggerBounds {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn get(&self) -> Bounds<Pixels> {
        self.0.get()
    }

    /// Add as a child of the control (it fills it, draws nothing; give the control
    /// `relative()`).
    #[must_use]
    pub fn track(&self) -> impl IntoElement + use<> {
        let cell = Rc::clone(&self.0);
        canvas(move |bounds, _, _| cell.set(bounds), |_, (), _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overlay_moves_away_from_the_side_it_opens_on() {
        assert_eq!(Side::Below.toward(), Toward::Down);
        assert_eq!(Side::Above.toward(), Toward::Up);
        assert_eq!(Side::After.toward(), Toward::Right);
        for side in [Side::Below, Side::Above, Side::After, Side::BelowCentred] {
            let (anchor, corner, [x, y]) = side.corners();
            assert_ne!(anchor, corner, "{side:?} sits outside its trigger");
            assert_eq!(
                x.abs() + y.abs(),
                1.0,
                "{side:?}: the gap runs along one axis"
            );
        }
    }
}
