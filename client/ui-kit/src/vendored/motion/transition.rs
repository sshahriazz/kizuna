// Adapted from gpui-base 0.13.0, `src/motion.rs` (`Transition`, `TransitionState`,
// `sample_transition`, `MotionStatus`, `MotionValue`) and `src/motion/timing.rs`, Copyright
// 2024 - 2026 Longbridge, Apache-2.0 (see `../LICENSE-APACHE` and `../NOTICE`). Changed for
// Kizuna:
// - caller-owned state only (`TransitionState`); the element-keyed `transition()` is gone;
// - time and the reduce-motion flag are arguments (`sample_at`), so the core runs without a
//   window; `sample` reads them from GPUI, asks the frame and checks the cost budget;
// - an interrupted transition jumps to its end and the next starts from there (docs/04 §7.1
//   rule 6) instead of CSS reversal shortening;
// - reduce motion is `Reduced::Instant` (gpui-base's `Finish`) or `Reduced::Fade`, the reduced
//   fade over `duration-reduced` with `ease-linear` (gpui-base's `Continue` kept the full time);
// - negative delays, iteration counts and directions were not copied;
// - the value type is GPUI's own `Interpolate`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Interpolate, Window};

use super::Curve;
use crate::motion::{Cost, budget};

/// How long a timed change waits, how long it runs and its curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub duration: Duration,
    pub delay: Duration,
    pub curve: Curve,
}

impl Timing {
    /// No wait and no time: the change is drawn in one frame.
    pub const INSTANT: Self = Self {
        duration: Duration::ZERO,
        delay: Duration::ZERO,
        curve: Curve::LINEAR,
    };

    #[must_use]
    pub const fn new(duration: Duration, curve: Curve) -> Self {
        Self {
            duration,
            delay: Duration::ZERO,
            curve,
        }
    }

    /// The same, starting `delay` later (`delay-content`).
    #[must_use]
    pub const fn after(self, delay: Duration) -> Self {
        Self { delay, ..self }
    }

    /// No running time: the change happens at once (zeroed motion, a zero token).
    #[must_use]
    pub fn is_instant(&self) -> bool {
        self.duration.is_zero()
    }

    /// The delay and the run together.
    #[must_use]
    pub fn length(&self) -> Duration {
        self.delay.saturating_add(self.duration)
    }

    /// Eased progress and status `elapsed` after the start. Never divides by a zero duration.
    #[must_use]
    pub fn at(&self, elapsed: Duration) -> (f32, Status) {
        let Some(active) = elapsed.checked_sub(self.delay) else {
            return (0.0, Status::Delayed);
        };
        if self.duration.is_zero() || active >= self.duration {
            return (1.0, Status::Finished);
        }
        let linear = active.as_secs_f32() / self.duration.as_secs_f32();
        (self.curve.sample(linear), Status::Running)
    }
}

/// Where a transition is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// At its target, nothing to do.
    Idle,
    /// Waiting out its delay.
    Delayed,
    Running,
    /// Reached its target on this sample.
    Finished,
}

impl Status {
    /// Still changing: the caller's view needs another frame.
    #[must_use]
    pub const fn is_moving(self) -> bool {
        matches!(self, Self::Delayed | Self::Running)
    }
}

/// What a transition becomes under reduce motion (docs/04 §7.2.5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reduced {
    /// Its end at once: movement of something that stays, colour changes, cross-fades.
    Instant,
    /// The reduced fade: opacity only, over this time (`duration-reduced`), `ease-linear`.
    Fade(Duration),
}

impl Reduced {
    /// The timing that replaces the transition's own.
    #[must_use]
    pub const fn timing(self) -> Timing {
        match self {
            Self::Instant => Timing::INSTANT,
            Self::Fade(duration) => Timing::new(duration, Curve::LINEAR),
        }
    }
}

/// A transition's timing, what it becomes under reduce motion, and its cost class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionPolicy {
    pub timing: Timing,
    pub reduced: Reduced,
    pub cost: Cost,
}

impl TransitionPolicy {
    /// The timing that runs, with reduce motion on or off.
    #[must_use]
    pub const fn effective(&self, reduce_motion: bool) -> Timing {
        if reduce_motion {
            self.reduced.timing()
        } else {
            self.timing
        }
    }
}

/// A sampled value and where its transition is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample<T> {
    pub value: T,
    pub status: Status,
}

#[derive(Debug, Clone, Copy)]
struct Run<T> {
    from: T,
    target: T,
    started: Instant,
    timing: Timing,
}

#[derive(Debug, Clone, Copy)]
enum State<T> {
    /// Never sampled: the first target is adopted (nothing animates on first appearance).
    Unset,
    /// Never sampled, but it enters from this value.
    From(T),
    /// At rest at a value.
    At(T),
    Run(Run<T>),
}

/// Caller-owned state for one timed value (docs/04 §7.1 rule 9): keep it with the row's or
/// view's data, so a virtualised row that scrolls out and back doesn't replay. Clones share
/// the state. Animate a phase (`f32`) and mix theme colours when drawing; never hold a colour.
pub struct Transition<T> {
    state: Rc<Cell<State<T>>>,
}

impl<T> std::fmt::Debug for Transition<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transition").finish_non_exhaustive()
    }
}

impl<T> Clone for Transition<T> {
    fn clone(&self) -> Self {
        Self {
            state: Rc::clone(&self.state),
        }
    }
}

impl<T> Default for Transition<T> {
    fn default() -> Self {
        Self {
            state: Rc::new(Cell::new(State::Unset)),
        }
    }
}

impl<T: Interpolate + Copy + PartialEq + 'static> Transition<T> {
    /// A transition whose first sample adopts its target.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A transition that travels from `start` to its first target.
    #[must_use]
    pub fn from(start: T) -> Self {
        Self {
            state: Rc::new(Cell::new(State::From(start))),
        }
    }

    /// Rests at `value` at once, ending any run (an exit that closes at once).
    pub fn jump_to(&self, value: T) {
        self.state.set(State::At(value));
    }

    /// The value it is heading for or resting at, once sampled.
    #[must_use]
    pub fn target(&self) -> Option<T> {
        match self.state.get() {
            State::Unset | State::From(_) => None,
            State::At(value) => Some(value),
            State::Run(run) => Some(run.target),
        }
    }

    /// The value toward `target` at `now`, under the policy's timing or its reduce-motion
    /// form. Pure: it asks for no frame and checks no budget (see [`Self::sample`]).
    pub fn sample_at(
        &self,
        target: T,
        policy: &TransitionPolicy,
        now: Instant,
        reduce_motion: bool,
    ) -> Sample<T> {
        self.step(target, policy.effective(reduce_motion), now).0
    }

    /// [`Self::sample_at`] while rendering: GPUI's clock and reduce-motion flag, a frame
    /// requested while the value moves, and a run the cost budget refuses drawn at its end.
    pub fn sample(
        &self,
        target: T,
        policy: &TransitionPolicy,
        window: &mut Window,
        cx: &mut App,
    ) -> Sample<T> {
        let now = cx.background_executor().now();
        let timing = policy.effective(cx.reduce_motion());
        let (sample, started) = self.step(target, timing, now);
        if let Some(length) = started
            && !budget::admit(policy.cost, now + length, window, cx)
        {
            self.jump_to(target);
            return Sample {
                value: target,
                status: Status::Finished,
            };
        }
        if sample.status.is_moving() {
            window.request_animation_frame();
        }
        sample
    }

    /// Advances to `now`; also returns the length of a run that started on this sample.
    fn step(&self, target: T, timing: Timing, now: Instant) -> (Sample<T>, Option<Duration>) {
        let rest = |status| Sample {
            value: target,
            status,
        };
        match self.state.get() {
            State::Unset => {
                self.state.set(State::At(target));
                (rest(Status::Idle), None)
            }
            State::At(value) | State::From(value) if value == target => {
                self.state.set(State::At(target));
                (rest(Status::Idle), None)
            }
            State::At(value) | State::From(value) => self.start(value, target, timing, now),
            // Interrupted: it jumps to its end, and the next starts from there (§7.1 rule 6).
            State::Run(run) if run.target != target => self.start(run.target, target, timing, now),
            State::Run(_) if timing.is_instant() => {
                self.state.set(State::At(target));
                (rest(Status::Finished), None)
            }
            State::Run(run) => {
                let elapsed = now.saturating_duration_since(run.started);
                let (progress, status) = run.timing.at(elapsed);
                if status == Status::Finished {
                    self.state.set(State::At(target));
                    return (rest(Status::Finished), None);
                }
                let value = T::interpolate(run.from, run.target, progress);
                (Sample { value, status }, None)
            }
        }
    }

    fn start(
        &self,
        from: T,
        target: T,
        timing: Timing,
        now: Instant,
    ) -> (Sample<T>, Option<Duration>) {
        if timing.is_instant() {
            self.state.set(State::At(target));
            let sample = Sample {
                value: target,
                status: Status::Finished,
            };
            return (sample, None);
        }
        self.state.set(State::Run(Run {
            from,
            target,
            started: now,
            timing,
        }));
        let (progress, status) = timing.at(Duration::ZERO);
        let value = T::interpolate(from, target, progress);
        (Sample { value, status }, Some(timing.length()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn policy(ms: u32, reduced: Reduced) -> TransitionPolicy {
        TransitionPolicy {
            timing: Timing::new(MS * ms, Curve::LINEAR),
            reduced,
            cost: Cost::Leaf,
        }
    }

    #[test]
    fn the_first_target_is_adopted_and_later_ones_travel() {
        let t0 = Instant::now();
        let p = policy(100, Reduced::Instant);
        let value = Transition::new();
        assert_eq!(value.sample_at(0.0_f32, &p, t0, false).status, Status::Idle);
        let s = value.sample_at(1.0, &p, t0, false);
        assert_eq!((s.value, s.status), (0.0, Status::Running));
        let s = value.sample_at(1.0, &p, t0 + MS * 50, false);
        assert!((s.value - 0.5).abs() < 1e-4);
        let s = value.sample_at(1.0, &p, t0 + MS * 100, false);
        assert_eq!((s.value, s.status), (1.0, Status::Finished));
        assert_eq!(
            value.sample_at(1.0, &p, t0 + MS * 200, false).status,
            Status::Idle
        );
    }

    #[test]
    fn an_interrupted_transition_jumps_to_its_end_and_starts_from_there() {
        let t0 = Instant::now();
        let p = policy(100, Reduced::Instant);
        let value = Transition::from(0.0_f32);
        value.sample_at(1.0, &p, t0, false);
        assert!((value.sample_at(1.0, &p, t0 + MS * 30, false).value - 0.3).abs() < 1e-4);
        let s = value.sample_at(0.0, &p, t0 + MS * 30, false);
        assert_eq!(
            (s.value, s.status),
            (1.0, Status::Running),
            "from the old end"
        );
        let s = value.sample_at(0.0, &p, t0 + MS * 80, false);
        assert!((s.value - 0.5).abs() < 1e-4, "full duration from there");
    }

    #[test]
    fn a_delay_holds_the_start() {
        let t0 = Instant::now();
        let mut p = policy(100, Reduced::Instant);
        p.timing = p.timing.after(MS * 40);
        let value = Transition::from(0.0_f32);
        let s = value.sample_at(1.0, &p, t0 + MS * 20, false);
        assert_eq!((s.value, s.status), (0.0, Status::Delayed));
        assert_eq!(
            value.sample_at(1.0, &p, t0 + MS * 30, false).status,
            Status::Delayed
        );
    }

    #[test]
    fn zero_time_and_reduce_motion_follow_their_rule() {
        let t0 = Instant::now();
        let zero = policy(0, Reduced::Fade(Duration::ZERO));
        let value = Transition::from(0.0_f32);
        let s = value.sample_at(1.0, &zero, t0, false);
        assert_eq!((s.value, s.status), (1.0, Status::Finished));

        let instant = policy(100, Reduced::Instant);
        let value = Transition::from(0.0_f32);
        assert_eq!(value.sample_at(1.0, &instant, t0, true).value, 1.0);

        let fade = TransitionPolicy {
            timing: Timing::new(MS * 300, Curve::LINEAR),
            reduced: Reduced::Fade(MS * 100),
            cost: Cost::Leaf,
        };
        let value = Transition::from(0.0_f32);
        value.sample_at(1.0, &fade, t0, true);
        let s = value.sample_at(1.0, &fade, t0 + MS * 50, true);
        assert!((s.value - 0.5).abs() < 1e-4, "the reduced fade's own time");
        assert_eq!(value.sample_at(1.0, &fade, t0 + MS * 100, true).value, 1.0);
    }

    #[test]
    fn reduce_motion_turned_on_mid_run_ends_it() {
        let t0 = Instant::now();
        let p = policy(100, Reduced::Instant);
        let value = Transition::from(0.0_f32);
        value.sample_at(1.0, &p, t0, false);
        let s = value.sample_at(1.0, &p, t0 + MS * 10, true);
        assert_eq!((s.value, s.status), (1.0, Status::Finished));
    }
}
