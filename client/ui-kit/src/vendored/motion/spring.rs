// Adapted from gpui-base 0.13.0, `src/motion.rs` (`Spring`, `SpringTransition`, `spring()`),
// Copyright 2024 - 2026 Longbridge, Apache-2.0 (see `../LICENSE-APACHE` and `../NOTICE`).
// Changed for Kizuna:
// - the state is caller-owned (`Spring`, a shared handle) instead of element-keyed, so a
//   virtualised row keeps its spring;
// - the physics come straight from the spring tokens (`SpringConfig`: stiffness, damping, mass,
//   docs/04 §7.2.3) with the unit's epsilon, not from a response time and damping ratio;
// - `Spring::from` starts a newly owned spring away from its target (GPUI's
//   `SpringAnimation::from`), for entrances;
// - a policy that snaps (motion zeroed) or reduce motion puts it at its target (§7.2.5), and so
//   does one gpui-base's checks would refuse (non-finite or negative physics, a zero
//   tolerance) or one that never settles, instead of panicking or running for ever;
// - each start and retarget books its expected settle in the cost budget, by owner;
// - time and the reduce-motion flag are arguments (`sample_at`), so it runs without a window;
//   `sample` reads them from GPUI, asks the frame and checks the cost budget.
// The stepping (advance over the elapsed frame under the old target, then adopt the new one,
// keeping position and velocity) is gpui-base's.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, SpringConfig, SpringState, SpringTarget, Window};

use crate::motion::Cost;
use crate::motion::budget::{self, Owner};

/// A spring token with the settling tolerance of what it moves, and its cost class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringPolicy {
    pub config: SpringConfig,
    /// Settled once within this of the target, in the value's own unit (docs/04 §7.2.3).
    pub epsilon: f32,
    /// Jump straight to the target (motion zeroed for tests).
    pub snap: bool,
    pub cost: Cost,
}

impl SpringPolicy {
    /// Physics that can run and settle: finite, positive stiffness, mass and damping (an
    /// undamped spring never settles), and a finite tolerance above zero (gpui-base's checks).
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let SpringConfig {
            stiffness,
            damping,
            mass,
        } = self.config;
        let positive = |v: f32| v.is_finite() && v > 0.0;
        positive(stiffness) && positive(damping) && positive(mass) && positive(self.epsilon)
    }
}

/// A sampled spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringSample {
    pub value: f32,
    /// Units a second.
    pub velocity: f32,
    /// Still travelling: the caller's view needs another frame.
    pub moving: bool,
}

#[derive(Debug, Clone, Copy)]
enum State {
    /// Never sampled: the first target is adopted.
    Unset,
    /// Never sampled, but it travels from this value.
    From(f32),
    Live {
        spring: SpringState,
        target: f32,
        updated: Instant,
    },
}

/// Caller-owned state for one spring (docs/04 §7.1 rules 6 and 9): retargeting keeps its
/// position and velocity, so a toggle pressed twice turns back smoothly. Clones share it.
#[derive(Debug, Clone)]
pub struct Spring {
    state: Rc<Cell<State>>,
}

impl Default for Spring {
    fn default() -> Self {
        Self {
            state: Rc::new(Cell::new(State::Unset)),
        }
    }
}

impl Spring {
    /// A spring whose first sample adopts its target (nothing animates on first appearance).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A spring that travels from `start` to its first target (an entering element).
    #[must_use]
    pub fn from(start: impl SpringTarget) -> Self {
        Self {
            state: Rc::new(Cell::new(State::From(start.target()))),
        }
    }

    /// Who this spring is in the cost budget (clones are the same owner).
    #[must_use]
    pub fn owner(&self) -> Owner {
        Owner::of(&self.state)
    }

    /// Puts it at rest on `value` at once.
    pub fn jump_to(&self, value: f32, now: Instant) {
        self.state.set(rest(value, now));
    }

    /// The spring toward `target` at `now`. Pure: no frame, no budget (see [`Self::sample`]).
    pub fn sample_at(
        &self,
        target: f32,
        policy: &SpringPolicy,
        now: Instant,
        reduce_motion: bool,
    ) -> SpringSample {
        self.step(target, policy, now, reduce_motion).0
    }

    /// [`Self::sample_at`] while rendering, for any spring target (pixels, a phase): GPUI's
    /// clock and reduce-motion flag, a frame requested while it travels, and a spring the cost
    /// budget refuses put at its target. Each start and retarget re-books its own slot until
    /// the new expected settle.
    pub fn sample<T: SpringTarget>(
        &self,
        target: T,
        policy: &SpringPolicy,
        window: &mut Window,
        cx: &mut App,
    ) -> T::Output {
        let now = cx.background_executor().now();
        let goal = target.target();
        let (sample, settles_in) = self.step(goal, policy, now, cx.reduce_motion());
        if let Some(settles_in) = settles_in {
            let admitted = now
                .checked_add(settles_in)
                .is_some_and(|until| budget::admit(policy.cost, self.owner(), until, window, cx));
            if !admitted {
                self.jump_to(goal, now);
                return target.resolve(goal);
            }
        }
        if sample.moving {
            window.request_animation_frame();
        }
        target.resolve(sample.value)
    }

    /// Advances to `now`; when it starts travelling or changes target, also how long it will
    /// take to settle.
    fn step(
        &self,
        target: f32,
        policy: &SpringPolicy,
        now: Instant,
        reduce_motion: bool,
    ) -> (SpringSample, Option<Duration>) {
        let settled = |state: &Cell<State>| {
            state.set(rest(target, now));
            (at(target), None)
        };
        let (spring, old_target, updated, from_rest) = match self.state.get() {
            State::Unset => return settled(&self.state),
            State::From(start) => (still(start), target, now, true),
            State::Live {
                spring,
                target: old,
                updated,
            } => {
                let at_rest = spring.velocity == 0.0 && spring.position == old;
                // The common case: nothing moves, nothing to step (gpui-base).
                if at_rest && old == target {
                    return (at(target), None);
                }
                (spring, old, updated, at_rest)
            }
        };
        if reduce_motion || policy.snap || !policy.is_valid() {
            return settled(&self.state);
        }
        // Advance over the frame that just elapsed under the old target, then adopt the new
        // one: position and velocity carry across the retarget.
        let elapsed = now.saturating_duration_since(updated).as_secs_f32();
        let stepped = policy.config.step(spring, old_target, elapsed);
        if policy.config.is_settled(stepped, target, policy.epsilon) {
            return settled(&self.state);
        }
        self.state.set(State::Live {
            spring: stepped,
            target,
            updated: now,
        });
        let settles_in = (from_rest || old_target != target)
            .then(|| policy.config.settle_time(stepped, target, policy.epsilon));
        let sample = SpringSample {
            value: stepped.position,
            velocity: stepped.velocity,
            moving: true,
        };
        (sample, settles_in)
    }
}

const fn still(position: f32) -> SpringState {
    SpringState {
        position,
        velocity: 0.0,
    }
}

const fn rest(value: f32, now: Instant) -> State {
    State::Live {
        spring: still(value),
        target: value,
        updated: now,
    }
}

const fn at(value: f32) -> SpringSample {
    SpringSample {
        value,
        velocity: 0.0,
        moving: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// Washi's `spring-snug` (500, 42, 1) on offsets (epsilon 0.25 px).
    fn snug() -> SpringPolicy {
        SpringPolicy {
            config: SpringConfig::new(500.0, 42.0, 1.0),
            epsilon: 0.25,
            snap: false,
            cost: Cost::Region,
        }
    }

    #[test]
    fn a_new_spring_adopts_its_first_target_and_from_travels() {
        let t0 = Instant::now();
        let spring = Spring::new();
        assert_eq!(spring.sample_at(40.0, &snug(), t0, false), at(40.0));
        let entering = Spring::from(0.0_f32);
        let s = entering.sample_at(40.0, &snug(), t0, false);
        assert!(s.moving && s.value == 0.0);
        let s = entering.sample_at(40.0, &snug(), t0 + MS * 50, false);
        assert!(s.value > 0.0 && s.value < 40.0 && s.velocity > 0.0);
    }

    #[test]
    fn a_double_toggle_turns_back_without_a_jump() {
        let t0 = Instant::now();
        let p = snug();
        let knob = Spring::new();
        knob.sample_at(0.0, &p, t0, false);
        let mut last = knob.sample_at(20.0, &p, t0, false);
        let mut t = t0;
        let mut biggest = 0.0_f32;
        // Toggle on, then off again 60 ms in, sampling every millisecond.
        for ms in 1..=400 {
            t = t0 + MS * ms;
            let target = if ms < 60 { 20.0 } else { 0.0 };
            let s = knob.sample_at(target, &p, t, false);
            biggest = biggest.max((s.value - last.value).abs());
            if ms == 60 {
                assert!(
                    s.velocity > 0.0,
                    "it keeps its velocity across the retarget"
                );
                assert!((s.value - last.value).abs() < 0.5, "and its position");
            }
            last = s;
        }
        // At 1 ms a frame, the fastest this spring moves over 20 px is well under 1 px.
        assert!(biggest < 0.5, "largest step {biggest} px: a jump");
        let settled = (1..=1000).any(|ms| knob.sample_at(0.0, &p, t + MS * ms, false) == at(0.0));
        assert!(settled, "it settles and stops asking for frames");
    }

    #[test]
    fn a_start_and_each_retarget_book_and_a_glide_does_not() {
        let t0 = Instant::now();
        let p = snug();
        let knob = Spring::new();
        knob.step(0.0, &p, t0, false);
        assert!(knob.step(20.0, &p, t0, false).1.is_some(), "a start books");
        assert!(
            knob.step(20.0, &p, t0 + MS * 16, false).1.is_none(),
            "gliding"
        );
        assert!(
            knob.step(0.0, &p, t0 + MS * 32, false).1.is_some(),
            "a retarget re-books"
        );
    }

    #[test]
    fn physics_that_cannot_run_or_settle_snap() {
        let t0 = Instant::now();
        let undamped = SpringPolicy {
            config: SpringConfig::new(500.0, 0.0, 1.0),
            ..snug()
        };
        let nan = SpringPolicy {
            config: SpringConfig::new(f32::NAN, 42.0, 1.0),
            ..snug()
        };
        let no_tolerance = SpringPolicy {
            epsilon: 0.0,
            ..snug()
        };
        assert!(snug().is_valid());
        for p in [undamped, nan, no_tolerance] {
            assert!(!p.is_valid(), "{p:?}");
            let spring = Spring::from(0.0_f32);
            assert_eq!(spring.sample_at(10.0, &p, t0, false), at(10.0));
        }
    }

    #[test]
    fn reduce_motion_and_snap_put_it_at_its_target() {
        let t0 = Instant::now();
        let spring = Spring::from(0.0_f32);
        assert_eq!(spring.sample_at(10.0, &snug(), t0, true), at(10.0));
        let snapping = SpringPolicy {
            snap: true,
            ..snug()
        };
        let spring = Spring::from(0.0_f32);
        assert_eq!(spring.sample_at(10.0, &snapping, t0, false), at(10.0));
    }
}
