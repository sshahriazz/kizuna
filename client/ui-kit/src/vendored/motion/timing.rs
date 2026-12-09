// Adapted from gpui-base 0.13.0, `src/motion/timing.rs` and `src/motion.rs` (`MotionStatus`),
// Copyright 2024 - 2026 Longbridge, Apache-2.0 (see `../LICENSE-APACHE` and `../NOTICE`).
// Changed for Kizuna: a timing is a duration, a delay and a `Curve` read from the tokens; it
// never divides by a zero duration (zeroed motion ends at once); reduce motion's forms are
// `Reduced::Instant` and `Reduced::Fade` (the reduced fade); negative delays, iteration counts
// and directions were not copied.

use std::time::Duration;

use super::Curve;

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
