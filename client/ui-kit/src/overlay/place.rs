//! Placement (docs/04 §5 "Overlay and dialog widths", §9.9): an overlay opens next to the
//! control that opened it (below or above it, or beside it: a submenu, a rail tile's tooltip),
//! `space-1` off, flips to the other side when that fits better, and
//! stays `overlay-window-margin` inside the window. Ported from v1; the gap and the margin are
//! tokens now, and an entering overlay starts its catalogue distance closer to its trigger
//! (§7.3 rows 9–10: it "moves away from its anchor"), which flips with it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, Anchored, App, Bounds, IntoElement, Pixels, Point, Styled as _, anchored, canvas, point,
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
    /// To the right, centred on it (a rail tile's tooltip).
    AfterCentred,
    /// To the left, centred on it.
    BeforeCentred,
}

impl Side {
    /// The way an overlay opening on this side moves as it enters (away from its trigger);
    /// pass it to the catalogue row (`choreography::popover(m, side.toward())`).
    #[must_use]
    pub const fn toward(self) -> Toward {
        match self {
            Self::Below | Self::BelowCentred => Toward::Down,
            Self::Above => Toward::Up,
            Self::After | Self::AfterCentred => Toward::Right,
            Self::BeforeCentred => Toward::Left,
        }
    }

    /// Whether an overlay drawn at `panel` sits on the other side of `trigger` from this one
    /// (GPUI flipped it for want of room).
    #[must_use]
    pub fn flipped(self, panel: Bounds<Pixels>, trigger: Bounds<Pixels>) -> bool {
        let (p, t) = (panel.center(), trigger.center());
        match self {
            Self::Below | Self::BelowCentred => p.y < t.y,
            Self::Above => p.y > t.y,
            Self::After | Self::AfterCentred => p.x < t.x,
            Self::BeforeCentred => p.x > t.x,
        }
    }

    /// The way it moves as it enters, drawn `flipped` or not: always away from its trigger.
    #[must_use]
    pub const fn toward_when(self, flipped: bool) -> Toward {
        match (self.toward(), flipped) {
            (Toward::Down, true) => Toward::Up,
            (Toward::Up, true) => Toward::Down,
            (Toward::Right, true) => Toward::Left,
            (Toward::Left, true) => Toward::Right,
            (toward, false) => toward,
        }
    }

    /// `(the overlay's corner, the trigger's corner it sits on, the gap's direction)`.
    const fn corners(self) -> (Anchor, Anchor, [f32; 2]) {
        match self {
            Self::Below => (Anchor::TopLeft, Anchor::BottomLeft, [0.0, 1.0]),
            Self::Above => (Anchor::BottomLeft, Anchor::TopLeft, [0.0, -1.0]),
            Self::After => (Anchor::TopLeft, Anchor::TopRight, [1.0, 0.0]),
            Self::BelowCentred => (Anchor::TopCenter, Anchor::BottomCenter, [0.0, 1.0]),
            Self::AfterCentred => (Anchor::LeftCenter, Anchor::RightCenter, [1.0, 0.0]),
            Self::BeforeCentred => (Anchor::RightCenter, Anchor::LeftCenter, [-1.0, 0.0]),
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

/// Where an entering overlay is drawn: `by` short of its resting place, back toward where it
/// comes from (it moves `toward`).
#[must_use]
pub fn short_of(toward: Toward, by: Pixels) -> Point<Pixels> {
    match toward {
        Toward::Up => point(Pixels::ZERO, by),
        Toward::Down => point(Pixels::ZERO, -by),
        Toward::Left => point(by, Pixels::ZERO),
        Toward::Right => point(-by, Pixels::ZERO),
    }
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
        assert_eq!(Side::AfterCentred.toward(), Toward::Right);
        assert_eq!(Side::BeforeCentred.toward(), Toward::Left);
        for side in [
            Side::Below,
            Side::Above,
            Side::After,
            Side::BelowCentred,
            Side::AfterCentred,
            Side::BeforeCentred,
        ] {
            let (anchor, corner, [x, y]) = side.corners();
            assert_ne!(anchor, corner, "{side:?} sits outside its trigger");
            assert_eq!(
                x.abs() + y.abs(),
                1.0,
                "{side:?}: the gap runs along one axis"
            );
        }
    }

    #[test]
    fn a_flipped_overlay_still_moves_away_from_its_trigger() {
        use gpui::{px, size};
        let trigger = Bounds::new(point(px(100.), px(300.)), size(px(80.), px(32.)));
        let below = Bounds::new(point(px(100.), px(336.)), size(px(200.), px(120.)));
        let above = Bounds::new(point(px(100.), px(176.)), size(px(200.), px(120.)));
        assert!(!Side::Below.flipped(below, trigger));
        assert!(Side::Below.flipped(above, trigger));
        assert!(Side::Above.flipped(below, trigger));
        assert_eq!(Side::Below.toward_when(true), Toward::Up);
        assert_eq!(Side::After.toward_when(true), Toward::Left);
        assert_eq!(Side::BelowCentred.toward_when(false), Toward::Down);
        // Beside it: GPUI flips it across at the window's edge, and it still moves away.
        let right = Bounds::new(point(px(184.), px(296.)), size(px(120.), px(40.)));
        let left = Bounds::new(point(px(-24.), px(296.)), size(px(120.), px(40.)));
        assert!(!Side::AfterCentred.flipped(right, trigger));
        assert!(Side::AfterCentred.flipped(left, trigger));
        assert!(Side::BeforeCentred.flipped(right, trigger));
        assert_eq!(Side::AfterCentred.toward_when(true), Toward::Left);
        assert_eq!(Side::BeforeCentred.toward_when(true), Toward::Right);
        // Short of its place: below its trigger it starts higher, above it lower.
        assert_eq!(short_of(Toward::Down, px(4.)).y, px(-4.));
        assert_eq!(short_of(Toward::Up, px(4.)).y, px(4.));
        assert_eq!(short_of(Toward::Right, px(4.)).x, px(-4.));
    }
}
