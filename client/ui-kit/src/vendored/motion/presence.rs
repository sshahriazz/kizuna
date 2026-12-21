// Adapted from gpui-base 0.13.0, `src/motion/presence.rs` (`Presence`, `PresencePhase`,
// `PresenceSample`), Copyright 2024 - 2026 Longbridge, Apache-2.0 (see `../LICENSE-APACHE` and
// `../NOTICE`). Changed for Kizuna:
// - the state is caller-owned (`Presence`, a shared handle over a `Transition<f32>`) instead of
//   element-keyed, so a list row or an overlay's owner keeps it;
// - entrance and exit have their own timing (an exit is shorter, docs/04 §7.2.1);
// - under reduce motion it takes the reduced fade (`duration-reduced`, linear) or ends at once,
//   per the choreography row, where gpui-base finished every presence at once; the sample says
//   so, and its entrance offset is then zero (opacity only, at the end position, §7.2.5);
// - an interrupted entrance jumps to its end and the exit fades from there (§7.1 rule 6),
//   instead of reversing from the sampled value;
// - `hide_now` closes at once (choosing a menu item); a leaving element is not interactive.

use std::time::Instant;

use gpui::{App, Pixels, Window};

use super::{Reduced, Status, Timing, Transition, TransitionPolicy};
use crate::motion::Cost;

/// Where a presence is (docs/04 §7.3: "Presence" keeps a leaving element mounted until its
/// exit ends, because GPUI has no exit API).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Entering,
    Present,
    Exiting,
    Absent,
}

/// An overlay's entrance and exit, what each becomes under reduce motion, and its cost class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresencePolicy {
    pub enter: Timing,
    pub exit: Timing,
    pub reduced_enter: Reduced,
    pub reduced_exit: Reduced,
    pub cost: Cost,
}

impl PresencePolicy {
    fn transition(&self, present: bool) -> TransitionPolicy {
        let (timing, reduced) = if present {
            (self.enter, self.reduced_enter)
        } else {
            (self.exit, self.reduced_exit)
        };
        TransitionPolicy::new(timing, reduced, self.cost)
    }
}

/// A sampled presence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresenceSample {
    pub phase: Phase,
    /// 0 absent … 1 present, eased (an entrance curve may pass 1 briefly).
    pub progress: f32,
    /// Reduce motion is on: draw opacity only, at the end position and size.
    pub reduced: bool,
}

impl PresenceSample {
    /// Mounted: anything but absent.
    #[must_use]
    pub const fn should_render(&self) -> bool {
        !matches!(self.phase, Phase::Absent)
    }

    /// Takes clicks and focus: a leaving element takes neither (§7.1 rule 4).
    #[must_use]
    pub const fn interactive(&self) -> bool {
        matches!(self.phase, Phase::Entering | Phase::Present)
    }

    /// Its opacity, 0–1.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        self.progress.clamp(0.0, 1.0)
    }

    /// How much of `travel` is still to go while it enters: `travel` at the start, 0 once
    /// present. An exit fades where it is, and reduce motion never moves it.
    #[must_use]
    pub fn entering_offset(&self, travel: Pixels) -> Pixels {
        if self.reduced || self.phase != Phase::Entering {
            Pixels::ZERO
        } else {
            travel * (1.0 - self.progress)
        }
    }
}

/// Caller-owned presence of one element: keep it beside the open flag. Clones share it.
#[derive(Debug, Clone)]
pub struct Presence {
    value: Transition<f32>,
}

impl Default for Presence {
    fn default() -> Self {
        Self::new()
    }
}

impl Presence {
    /// Absent until first shown, so showing it enters.
    #[must_use]
    pub fn new() -> Self {
        Self {
            value: Transition::from(0.0),
        }
    }

    /// Takes whatever it is first sampled as, with no animation: a restored screen, or an item
    /// mounted because it scrolled into view (a row that was already there must not enter
    /// again; §7.1 rule 9). Make one with [`Self::new`] only for an item that really arrives.
    #[must_use]
    pub fn settled() -> Self {
        Self {
            value: Transition::new(),
        }
    }

    /// Who this presence is in the cost budget (clones are the same owner).
    #[must_use]
    pub fn owner(&self) -> crate::motion::budget::Owner {
        self.value.owner()
    }

    /// Gone at once, with no exit (choosing a menu item closes it at once, §7.3 row 10).
    pub fn hide_now(&self) {
        self.value.jump_to(0.0);
    }

    /// Present at once, with no entrance (a pane that moves from beside the main pane to over
    /// it as the window is resized, §7.3 row 16).
    pub fn show_now(&self) {
        self.value.jump_to(1.0);
    }

    /// Where it is at `now`. Pure: no frame, no budget (see [`Self::sample`]).
    pub fn sample_at(
        &self,
        present: bool,
        policy: &PresencePolicy,
        now: Instant,
        reduce_motion: bool,
    ) -> PresenceSample {
        let sample = self.value.sample_at(
            target(present),
            &policy.transition(present),
            now,
            reduce_motion,
        );
        presence(present, sample.value, sample.status, reduce_motion)
    }

    /// [`Self::sample_at`] while rendering, with GPUI's clock and reduce-motion flag, a frame
    /// requested while it changes, and the cost budget checked.
    pub fn sample(
        &self,
        present: bool,
        policy: &PresencePolicy,
        window: &mut Window,
        cx: &mut App,
    ) -> PresenceSample {
        let sample = self
            .value
            .sample(target(present), &policy.transition(present), window, cx);
        presence(present, sample.value, sample.status, cx.reduce_motion())
    }
}

const fn target(present: bool) -> f32 {
    if present { 1.0 } else { 0.0 }
}

fn presence(present: bool, progress: f32, status: Status, reduced: bool) -> PresenceSample {
    let phase = match (status.is_moving(), present) {
        (true, true) => Phase::Entering,
        (true, false) => Phase::Exiting,
        (false, true) => Phase::Present,
        (false, false) => Phase::Absent,
    };
    PresenceSample {
        phase,
        progress,
        reduced,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::px;

    use super::*;
    use crate::motion::Curve;

    const MS: Duration = Duration::from_millis(1);

    fn policy() -> PresencePolicy {
        PresencePolicy {
            enter: Timing::new(MS * 200, Curve::LINEAR),
            exit: Timing::new(MS * 100, Curve::LINEAR),
            reduced_enter: Reduced::Fade(MS * 80),
            reduced_exit: Reduced::Instant,
            cost: Cost::Leaf,
        }
    }

    #[test]
    fn it_enters_stays_exits_and_is_then_absent() {
        let p = presence_of(policy());
        let s = p(true, 0, false);
        assert_eq!(s.phase, Phase::Entering);
        assert_eq!(s.entering_offset(px(8.0)), px(8.0));
        let s = p(true, 100, false);
        assert!((s.opacity() - 0.5).abs() < 1e-4 && s.interactive());
        assert_eq!(s.entering_offset(px(8.0)), px(4.0));
        assert_eq!(p(true, 200, false).phase, Phase::Present);
        let s = p(false, 300, false);
        assert_eq!(s.phase, Phase::Exiting);
        assert!(!s.interactive() && s.should_render());
        assert_eq!(
            s.entering_offset(px(8.0)),
            Pixels::ZERO,
            "exits fade where they are"
        );
        let s = p(false, 400, false);
        assert_eq!(s.phase, Phase::Absent);
        assert!(!s.should_render());
    }

    #[test]
    fn reduce_motion_takes_the_reduced_fade_with_no_movement() {
        let p = presence_of(policy());
        let s = p(true, 0, true);
        assert_eq!((s.phase, s.reduced), (Phase::Entering, true));
        assert_eq!(s.entering_offset(px(8.0)), Pixels::ZERO);
        assert!(
            (p(true, 40, true).opacity() - 0.5).abs() < 1e-4,
            "over duration-reduced"
        );
        assert_eq!(p(true, 80, true).phase, Phase::Present);
        assert_eq!(
            p(false, 81, true).phase,
            Phase::Absent,
            "this exit is instant"
        );
    }

    #[test]
    fn hide_now_and_settled_skip_the_animation() {
        let t0 = Instant::now();
        let shown = Presence::new();
        shown.sample_at(true, &policy(), t0, false);
        shown.hide_now();
        assert_eq!(
            shown.sample_at(false, &policy(), t0, false).phase,
            Phase::Absent
        );
        let restored = Presence::settled();
        assert_eq!(
            restored.sample_at(true, &policy(), t0, false).phase,
            Phase::Present
        );
    }

    /// Samples one presence at `ms` after a fixed start.
    fn presence_of(policy: PresencePolicy) -> impl Fn(bool, u32, bool) -> PresenceSample {
        let t0 = Instant::now();
        let presence = Presence::new();
        move |present, ms, reduce| presence.sample_at(present, &policy, t0 + MS * ms, reduce)
    }
}
