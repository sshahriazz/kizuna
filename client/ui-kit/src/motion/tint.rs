//! Tints that settle back to their surface (docs/04 §7.3 rows 22, 25–27, 30, 66): colour only,
//! nothing moves, over `duration-settle` with `ease-settle`. Under reduce motion a tint that
//! carries meaning (a jumped-to message) shows at full strength for the hold time, then goes at
//! once (a timer, not an animation); a tint that only decorates (sent, arrived, dropped) is not
//! shown (§7.2.5). The timer is asked for again on every render until the hold has passed, so
//! one that fires early, or reduce motion turned on mid-settle, still ends the hold.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Window};

use super::budget::{self, Owner};
use super::{Cost, Wake};
use crate::theme::{ActiveTheme, Motion};
use crate::vendored::motion::{Curve, Status, Timing};

/// Whether the tint says something or only decorates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TintKind {
    /// A jumped-to message: under reduce motion, held then removed.
    Meaningful,
    /// A sent, arrived or dropped item: under reduce motion, not shown.
    Decor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Off,
    /// Full strength, not settling yet (a message still pending).
    Held,
    /// Starts settling on the next sample.
    Pending,
    Since(Instant),
}

/// Caller-owned tint state for one row (keep it with the row, so scrolling back doesn't
/// replay). Clones share it. Its strength (1 full tint, 0 the surface) mixes theme colours
/// when the row draws.
#[derive(Debug, Clone)]
pub struct Tint {
    state: Rc<Cell<State>>,
    wake: Wake,
}

impl Default for Tint {
    fn default() -> Self {
        Self {
            state: Rc::new(Cell::new(State::Off)),
            wake: Wake::new(),
        }
    }
}

impl Tint {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows the tint at full strength until [`Self::play`] (row 25: kept while pending).
    pub fn hold(&self) {
        self.state.set(State::Held);
    }

    /// Settles the tint back to the surface, starting at the next sample (the moment itself:
    /// sent and confirmed, arrived, jumped to, dropped).
    pub fn play(&self) {
        self.state.set(State::Pending);
    }

    /// Removes it at once.
    pub fn stop(&self) {
        self.state.set(State::Off);
    }

    /// Its strength at `now`. Pure: no frame, no timer, no budget (see [`Self::sample`]).
    pub fn strength_at(&self, kind: TintKind, motion: &Motion, now: Instant, reduce: bool) -> f32 {
        self.step(kind, motion, now, reduce).0
    }

    /// When a meaningful tint held under reduce motion must be looked at again: the end of its
    /// hold. `None` when nothing waits.
    #[must_use]
    pub fn wakes_at(&self, kind: TintKind, motion: &Motion, reduce: bool) -> Option<Instant> {
        match self.state.get() {
            State::Since(since) if reduce && kind == TintKind::Meaningful => {
                since.checked_add(motion.reduce.tint_hold)
            }
            _ => None,
        }
    }

    /// [`Self::strength_at`] while rendering: frames while it settles, a timer for the end of a
    /// meaningful tint's hold under reduce motion (set again until the hold has passed), and a
    /// settle the row budget refuses removed.
    pub fn sample(&self, kind: TintKind, window: &mut Window, cx: &mut App) -> f32 {
        let now = cx.background_executor().now();
        let reduce = cx.reduce_motion();
        let motion = cx.theme().motion;
        let (strength, started) = self.step(kind, &motion, now, reduce);
        if reduce {
            if let Some(at) = self.wakes_at(kind, &motion, reduce) {
                self.wake.at(at, window, cx);
            }
            return strength;
        }
        let owner = Owner::of(&self.state);
        if started && !budget::admit(Cost::Row, owner, now + settle(&motion).length(), window, cx) {
            self.stop();
            return 0.0;
        }
        if matches!(self.state.get(), State::Since(_)) {
            window.request_animation_frame();
        }
        strength
    }

    /// Strength at `now`, and whether the settle (or the reduced hold) started on this sample.
    fn step(&self, kind: TintKind, motion: &Motion, now: Instant, reduce: bool) -> (f32, bool) {
        let (since, started) = match self.state.get() {
            State::Off => return (0.0, false),
            State::Held if reduce && kind == TintKind::Decor => return (0.0, false),
            State::Held => return (1.0, false),
            State::Pending => {
                self.state.set(State::Since(now));
                (now, true)
            }
            State::Since(since) => (since, false),
        };
        let elapsed = now.saturating_duration_since(since);
        if reduce {
            let held = kind == TintKind::Meaningful && elapsed < motion.reduce.tint_hold;
            if !held {
                self.stop();
            }
            return (if held { 1.0 } else { 0.0 }, started && held);
        }
        let (progress, status) = settle(motion).at(elapsed);
        if status == Status::Finished {
            self.stop();
            return (0.0, false);
        }
        (1.0 - progress, started)
    }
}

/// `duration-settle` with `ease-settle`.
const fn settle(motion: &Motion) -> Timing {
    Timing::new(
        motion.duration.settle.enter,
        Curve::of(&motion.easing.settle),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    fn motion() -> Motion {
        Theme::new(Identity::ALL[0], Variant::Light, Density::Comfortable, 1.0).motion
    }

    #[test]
    fn a_tint_settles_back_to_the_surface() {
        let m = motion();
        let t0 = Instant::now();
        let tint = Tint::new();
        tint.hold();
        assert_eq!(
            tint.strength_at(TintKind::Decor, &m, t0, false),
            1.0,
            "held while pending"
        );
        tint.play();
        assert_eq!(tint.strength_at(TintKind::Decor, &m, t0, false), 1.0);
        let half = tint.strength_at(TintKind::Decor, &m, t0 + m.duration.settle.enter / 2, false);
        assert!(half > 0.0 && half < 1.0);
        let end = t0 + m.duration.settle.enter;
        assert_eq!(tint.strength_at(TintKind::Decor, &m, end, false), 0.0);
    }

    #[test]
    fn under_reduce_motion_meaning_holds_and_decoration_is_not_shown() {
        let m = motion();
        let t0 = Instant::now();
        let decor = Tint::new();
        decor.play();
        assert_eq!(decor.strength_at(TintKind::Decor, &m, t0, true), 0.0);
        let jump = Tint::new();
        jump.play();
        assert_eq!(jump.strength_at(TintKind::Meaningful, &m, t0, true), 1.0);
        let late = t0 + m.reduce.tint_hold;
        assert_eq!(
            jump.strength_at(TintKind::Meaningful, &m, late, true),
            0.0,
            "then gone"
        );
    }

    #[test]
    fn a_hold_woken_early_keeps_waiting_for_its_end() {
        let m = motion();
        let t0 = Instant::now();
        let ms = std::time::Duration::from_millis(1);
        let jump = Tint::new();
        let kind = TintKind::Meaningful;
        jump.play();
        assert_eq!(jump.strength_at(kind, &m, t0, true), 1.0);
        let end = t0 + m.reduce.tint_hold;
        assert_eq!(jump.wakes_at(kind, &m, true), Some(end));
        // The timer fired a millisecond early: still held, and it asks for its end again.
        assert_eq!(jump.strength_at(kind, &m, end - ms, true), 1.0);
        assert_eq!(jump.wakes_at(kind, &m, true), Some(end));
        assert_eq!(jump.strength_at(kind, &m, end, true), 0.0);
        assert_eq!(
            jump.wakes_at(kind, &m, true),
            None,
            "nothing more to wait for"
        );
    }

    #[test]
    fn reduce_motion_turned_on_mid_settle_holds_then_ends() {
        let m = motion();
        let t0 = Instant::now();
        let jump = Tint::new();
        let kind = TintKind::Meaningful;
        jump.play();
        assert_eq!(jump.strength_at(kind, &m, t0, false), 1.0);
        let mid = t0 + m.duration.settle.enter / 3;
        assert!(jump.strength_at(kind, &m, mid, false) < 1.0, "settling");
        assert_eq!(
            jump.strength_at(kind, &m, mid, true),
            1.0,
            "held, not fading"
        );
        assert_eq!(
            jump.wakes_at(kind, &m, true),
            Some(t0 + m.reduce.tint_hold),
            "a timer, not frames"
        );
        let decor = Tint::new();
        decor.play();
        decor.strength_at(TintKind::Decor, &m, t0, false);
        assert_eq!(decor.strength_at(TintKind::Decor, &m, mid, true), 0.0);
        assert_eq!(decor.wakes_at(TintKind::Decor, &m, true), None);
    }

    #[test]
    fn zeroed_motion_shows_no_tint() {
        let m = motion().zeroed();
        let tint = Tint::new();
        tint.play();
        assert_eq!(
            tint.strength_at(TintKind::Meaningful, &m, Instant::now(), false),
            0.0
        );
    }
}
