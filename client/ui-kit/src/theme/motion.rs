//! Motion tokens on the theme (docs/04 §7.2): every time, curve and spring a transition reads.
//! Tests zero them ([`Motion::zeroed`], `theme::set_motion_zeroed`), so nothing waits.

use std::time::Duration;

use gpui::{Pixels, SpringConfig};

use crate::tokens::{
    Burst, DelaySet, DurationPair, DurationSet, EMOJI, EasingSet, EasingToken, EmojiMotion,
    IconMotion, MotionTokens, MoveSet, SPRING_EPSILON, STEP, SpringEpsilon, SpringSet, StepLoop,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub duration: DurationSet<DurationPair>,
    pub delay: DelaySet<Duration>,
    /// How far things travel as they enter.
    pub moves: MoveSet<Pixels>,
    pub easing: EasingSet<EasingToken>,
    pub spring: SpringSet<SpringConfig>,
    pub spring_epsilon: SpringEpsilon,
    pub icon: IconMotion,
    pub burst: Burst,
    pub emoji: EmojiMotion,
    /// The stepping loop's values (typing dots that step).
    pub step: StepLoop,
    /// Springs jump straight to their target (motion zeroed for tests).
    pub snap_springs: bool,
}

impl Motion {
    #[must_use]
    pub const fn of(tokens: &MotionTokens) -> Self {
        Self {
            duration: tokens.durations,
            delay: tokens.delays,
            moves: tokens.moves,
            easing: tokens.easings,
            spring: tokens.springs,
            spring_epsilon: SPRING_EPSILON,
            icon: tokens.icon,
            burst: tokens.burst,
            emoji: EMOJI,
            step: STEP,
            snap_springs: false,
        }
    }

    /// The same motion with every duration and delay zero and springs that snap: a test sees
    /// each transition's end state at once. Distances and curves stay.
    #[must_use]
    pub fn zeroed(self) -> Self {
        Self {
            duration: self.duration.map(|_| DurationPair::ZERO),
            delay: self.delay.map(|_| Duration::ZERO),
            icon: self.icon.without_time(),
            emoji: self.emoji.without_time(),
            snap_springs: true,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Identity;

    #[test]
    fn zeroed_motion_has_no_time_left() {
        for identity in Identity::ALL {
            let motion = Motion::of(&identity.tokens().motion).zeroed();
            assert!(
                motion
                    .duration
                    .fields()
                    .iter()
                    .all(|d| **d == DurationPair::ZERO)
            );
            assert!(motion.delay.fields().iter().all(|d| d.is_zero()));
            assert_eq!(motion.icon, motion.icon.without_time());
            assert!(motion.snap_springs);
        }
    }

    #[test]
    fn exits_are_never_longer_than_entrances() {
        for identity in Identity::ALL {
            let motion = Motion::of(&identity.tokens().motion);
            for (name, d) in DurationSet::<DurationPair>::NAMES
                .iter()
                .zip(motion.duration.fields())
            {
                assert!(
                    d.exit <= d.enter,
                    "{identity:?} {name}: exit {:?} > in {:?}",
                    d.exit,
                    d.enter
                );
            }
        }
    }
}
