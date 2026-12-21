//! Motion tokens on the theme (docs/04 §7.2): every time, curve, spring, distance and loop value
//! a transition reads. Tests zero them ([`Motion::zeroed`], `theme::set_motion_zeroed`), so
//! nothing waits.
//!
//! Zeroed, a loop's period (`duration-loop`, `-pulse`, `-spin`) or `delay-toast` is 0: the
//! motion module (K4) treats a zero period as "static" and never divides by it.

use std::time::Duration;

use gpui::{Pixels, SpringConfig};

use crate::tokens::{
    BUDGET, Burst, DelaySet, DurationPair, DurationSet, EMOJI, EasingSet, EasingToken, EmojiMotion,
    IconMotion, LOOPS, Loops, MOTION_RULES, MOVEMENT, MotionBudget, MotionRules, MotionTokens,
    MoveSet, Movement, REDUCE_MOTION, ReduceMotion, SPRING_EPSILON, STEP, SpringEpsilon, SpringSet,
    StepLoop,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub duration: DurationSet<DurationPair>,
    pub delay: DelaySet<Duration>,
    /// How far things travel as they enter (`move-*`).
    pub moves: MoveSet<Pixels>,
    /// The fixed entrance distances and limits of the movement table.
    pub movement: Movement,
    pub easing: EasingSet<EasingToken>,
    pub spring: SpringSet<SpringConfig>,
    pub spring_epsilon: SpringEpsilon,
    pub icon: IconMotion,
    pub burst: Burst,
    pub emoji: EmojiMotion,
    pub loops: Loops,
    /// The stepping loop's values (typing dots that step).
    pub step: StepLoop,
    /// Reduce motion's own values (the meaningful tint's hold).
    pub reduce: ReduceMotion,
    /// The movement caps, the badge debounce and the arrival tint's quiet time.
    pub rules: MotionRules,
    /// Each cost class's frame budget (docs/04 §7.4); zeroing motion leaves it.
    pub budget: MotionBudget,
    /// Springs jump straight to their target (motion zeroed for tests).
    pub snap_springs: bool,
}

impl Motion {
    #[must_use]
    pub(crate) const fn of(tokens: &MotionTokens) -> Self {
        Self {
            duration: tokens.durations,
            delay: tokens.delays,
            moves: tokens.moves,
            movement: MOVEMENT,
            easing: tokens.easings,
            spring: tokens.springs,
            spring_epsilon: SPRING_EPSILON,
            icon: tokens.icon,
            burst: tokens.burst,
            emoji: EMOJI,
            loops: LOOPS,
            step: STEP,
            reduce: REDUCE_MOTION,
            rules: MOTION_RULES,
            budget: BUDGET,
            snap_springs: false,
        }
    }

    /// The same motion with every duration, delay and hold zero, the emoji clock stopped
    /// (`fps` 0, docs/04 §8.8.3) and springs that snap: a test sees each transition's end
    /// state at once. Distances and curves stay, and so do `delay-type-ahead`, `delay-search`
    /// and `delay-list-settle` (input timing).
    #[must_use]
    pub fn zeroed(self) -> Self {
        Self {
            duration: self.duration.map(|_| DurationPair::ZERO),
            delay: DelaySet {
                // Input timing, not motion: how long a pause between letters ends a type-ahead
                // search (§11.2). Zeroed, every letter would start a new search, so a keyboard
                // test with motion zeroed would type differently from a person.
                type_ahead: self.delay.type_ahead,
                // Input timing too: the pause in a search field before it asks the server
                // (§7.2.1). Zeroed, a test would send a search for every letter typed, which is
                // what the pause exists to avoid.
                search: self.delay.search,
                // Input timing too: how long the reader leaves the message list still before
                // rows loaded mid-scroll get their height estimate (§9.6). Zeroed, a hint would
                // land mid-flick, which is what it exists to avoid.
                list_settle: self.delay.list_settle,
                ..self.delay.map(|_| Duration::ZERO)
            },
            icon: self.icon.without_time(),
            emoji: self.emoji.without_time(),
            loops: self.loops.without_time(),
            reduce: self.reduce.without_time(),
            rules: self.rules.without_time(),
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
            let durations = motion.duration.fields();
            assert!(durations.iter().all(|d| **d == DurationPair::ZERO));
            let delays = DelaySet::<Duration>::NAMES
                .iter()
                .zip(motion.delay.fields());
            let input_timing = ["delay-type-ahead", "delay-search", "delay-list-settle"];
            for (name, d) in delays.filter(|(name, _)| !input_timing.contains(*name)) {
                assert!(d.is_zero(), "{identity:?} {name}");
            }
            assert_eq!(motion.icon, motion.icon.without_time());
            assert_eq!(motion.emoji.fps, 0.0, "the emoji clock stops every play");
            assert!(motion.emoji.hover_max.is_zero());
            let loops = &motion.loops;
            for item in [loops.typing_dots, loops.skeleton, loops.spinner] {
                assert!(item.stagger.is_zero());
            }
            assert!(motion.reduce.tint_hold.is_zero());
            assert!(motion.rules.badge_debounce.is_zero());
            assert!(motion.rules.arrival_tint_quiet.is_zero());
            assert!(motion.snap_springs);
        }
    }

    #[test]
    fn zeroed_motion_keeps_the_type_ahead_pause() {
        for identity in Identity::ALL {
            let motion = Motion::of(&identity.tokens().motion);
            assert!(
                !motion.delay.type_ahead.is_zero(),
                "{identity:?}: a real pause"
            );
            assert_eq!(
                motion.zeroed().delay.type_ahead,
                motion.delay.type_ahead,
                "{identity:?}: input timing, not motion"
            );
        }
    }

    #[test]
    fn zeroed_motion_keeps_the_list_settle_time() {
        for identity in Identity::ALL {
            let motion = Motion::of(&identity.tokens().motion);
            assert!(!motion.delay.list_settle.is_zero(), "{identity:?}");
            assert_eq!(
                motion.zeroed().delay.list_settle,
                motion.delay.list_settle,
                "{identity:?}: input timing, not motion"
            );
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
