//! Timings and springs built from the theme's motion tokens (docs/04 §7.2), so nothing in the
//! kit spells a time: an entrance takes the duration's in time and `ease-enter`, an exit its
//! exit time and `ease-exit`, an in-place change its in time and `ease-move`.

use crate::theme::Motion;
use crate::tokens::DurationPair;
use crate::vendored::motion::{Curve, Reduced, SpringPolicy, Timing};

use super::Cost;

/// Something entering over `duration` (`ease-enter`).
#[must_use]
pub const fn enter(motion: &Motion, duration: DurationPair) -> Timing {
    Timing::new(duration.enter, Curve::of(&motion.easing.enter))
}

/// Something leaving over `duration`'s exit time (`ease-exit`).
#[must_use]
pub const fn exit(motion: &Motion, duration: DurationPair) -> Timing {
    Timing::new(duration.exit, Curve::of(&motion.easing.exit))
}

/// Something on screen changing state in place over `duration` (`ease-move`).
#[must_use]
pub const fn change(motion: &Motion, duration: DurationPair) -> Timing {
    Timing::new(duration.enter, Curve::of(&motion.easing.move_))
}

/// The reduced fade in and out (`duration-reduced`, `ease-linear`, §7.2.5).
#[must_use]
pub const fn reduced_fade(motion: &Motion) -> (Reduced, Reduced) {
    (
        Reduced::Fade(motion.duration.reduced.enter),
        Reduced::Fade(motion.duration.reduced.exit),
    )
}

/// Which spring token (§7.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpringToken {
    /// Panes and the sidebar opening, sheets, the toast gap, the banner, scrolling.
    Settle,
    /// Small controls and closing: the knob, underlines, the reorder gap, progress.
    Snug,
    /// Delight only: the reaction emoji you add.
    Lift,
}

/// What a spring moves, which sets when it counts as settled (§7.2.3's epsilon).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Size,
    Offset,
    Opacity,
}

/// A spring token on a unit, in a cost class. Zeroed motion snaps it.
#[must_use]
pub fn spring(motion: &Motion, token: SpringToken, unit: Unit, cost: Cost) -> SpringPolicy {
    let config = match token {
        SpringToken::Settle => motion.spring.settle,
        SpringToken::Snug => motion.spring.snug,
        SpringToken::Lift => motion.spring.lift,
    };
    let epsilon = match unit {
        Unit::Size => motion.spring_epsilon.size.as_f32(),
        Unit::Offset => motion.spring_epsilon.offset.as_f32(),
        Unit::Opacity => motion.spring_epsilon.opacity,
    };
    SpringPolicy {
        config,
        epsilon,
        snap: motion.snap_springs,
        cost,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn exits_use_their_own_time_and_zeroed_springs_snap() {
        for identity in Identity::ALL {
            let theme = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0);
            let m = &theme.motion;
            assert_eq!(exit(m, m.duration.medium).duration, m.duration.medium.exit);
            assert_eq!(
                enter(m, m.duration.medium).duration,
                m.duration.medium.enter
            );
            let knob = spring(m, SpringToken::Snug, Unit::Offset, Cost::Region);
            assert!(!knob.snap && knob.epsilon > 0.0);
            let zeroed = m.zeroed();
            assert!(spring(&zeroed, SpringToken::Snug, Unit::Offset, Cost::Region).snap);
            assert!(enter(&zeroed, zeroed.duration.medium).is_instant());
            let (fade_in, fade_out) = reduced_fade(&zeroed);
            assert!(fade_in.timing().is_instant() && fade_out.timing().is_instant());
        }
    }
}
