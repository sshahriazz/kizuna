//! Tints that settle back to their surface (docs/04 §7.3 rows 22, 25–27, 30, 66): colour only,
//! nothing moves, over `duration-settle` with `ease-settle`. Under reduce motion a tint that
//! carries meaning (a jumped-to message) shows at full strength for the hold time, then goes at
//! once (a timer, not an animation); a tint that only decorates (sent, arrived, dropped) is not
//! shown (§7.2.5).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Window};

use super::{Cost, budget};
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
}

impl Default for Tint {
    fn default() -> Self {
        Self {
            state: Rc::new(Cell::new(State::Off)),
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

    /// [`Self::strength_at`] while rendering: frames while it settles, one timer for a held
    /// meaningful tint under reduce motion, and a settle the row budget refuses removed.
    pub fn sample(&self, kind: TintKind, window: &mut Window, cx: &mut App) -> f32 {
        let now = cx.background_executor().now();
        let reduce = cx.reduce_motion();
        let motion = cx.theme().motion;
        let (strength, started) = self.step(kind, &motion, now, reduce);
        if reduce {
            if started && strength > 0.0 {
                wake_after(motion.reduce.tint_hold, window, cx);
            }
            return strength;
        }
        if started && !budget::admit(Cost::Row, now + settle(&motion).length(), window, cx) {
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

/// Redraws the current view once `after` has passed (the reduced tint's end: a timer).
fn wake_after(after: Duration, window: &Window, cx: &App) {
    let view = window.current_view();
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(after).await;
            cx.update(move |_, cx| cx.notify(view)).ok();
        })
        .detach();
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
