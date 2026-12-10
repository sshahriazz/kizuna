//! A number that changes while it is shown (docs/04 §7.3 rows 33, 48, 49, 53): a mention badge
//! on a sidebar row or the rail, the jump pill's count, and a reaction chip's count.
//!
//! - **Row 48:** a badge that appears fades in (`duration-micro`); it goes at once when read.
//! - **Rows 49 and 33:** a new count cross-fades in place: the old number fades out as the new
//!   one fades in (`duration-micro`, `ease-move`); a change of width (9 → 10) is at once. A
//!   badge whose count changed less than `badge-debounce` ago changes at once, so a busy
//!   channel doesn't flicker; the pill's count always cross-fades.
//! - Nothing moves on first appearance: a badge already there when its row is drawn (a row
//!   scrolled back, a restored screen) is simply there (§7.1 rule 9). Under reduce motion every
//!   change is at once.
//!
//! The state is the caller's ([`CountMotion`], kept with the row's data, as every kit sampler
//! is), so a virtualised row that scrolls out and back doesn't replay.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Window};

use crate::ActiveTheme as _;
use crate::motion::choreography;
use crate::motion::{Cost, Presence, PresencePolicy, Transition, TransitionPolicy};
use crate::theme::Motion;

/// Which catalogue rows a count follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CountRule {
    /// A mention badge (rows 48–49): appears fading in, goes at once, cross-fades its number
    /// unless it changed within `badge-debounce`. Region cost: the sidebar or the rail, once.
    Badge,
    /// The jump pill's number (row 33): cross-fades every change. Leaf cost: the pill's view.
    Pill,
    /// A reaction chip's count (rows 53, 55, 56): cross-fades every change over
    /// `duration-small`. Row cost: the message row.
    Reaction,
}

impl CountRule {
    fn policies(self, m: &Motion) -> (TransitionPolicy, PresencePolicy, Option<Duration>) {
        match self {
            Self::Badge => (
                choreography::cross_fade(m, false, Cost::Region),
                choreography::note(m, Cost::Region).presence,
                Some(m.rules.badge_debounce),
            ),
            Self::Pill => (
                choreography::cross_fade(m, false, Cost::Leaf),
                choreography::note(m, Cost::Leaf).presence,
                None,
            ),
            Self::Reaction => (
                choreography::cross_fade(m, true, Cost::Row),
                choreography::note(m, Cost::Row).presence,
                None,
            ),
        }
    }
}

/// What to draw this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CountFrame {
    /// The count now.
    pub count: u32,
    /// The new number's opacity (1 once its cross-fade ends).
    pub opacity: f32,
    /// The number before, fading out where the new one is, while it does.
    pub leaving: Option<(u32, f32)>,
    /// The badge's own opacity (row 48); 0 once it has gone. Always 1 for the pill.
    pub shown: f32,
}

impl CountFrame {
    /// `count` as it is, with no motion: shown while above 0.
    #[must_use]
    pub const fn still(count: u32) -> Self {
        Self {
            count,
            opacity: 1.0,
            leaving: None,
            shown: if count > 0 { 1.0 } else { 0.0 },
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    count: Option<u32>,
    before: Option<u32>,
    changed: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Same,
    Fade,
    AtOnce,
}

/// Caller-owned motion of one count (a row's badge, the pill's number). Clones share it.
#[derive(Debug, Clone)]
pub struct CountMotion {
    seen: Rc<Cell<Seen>>,
    number: Transition<f32>,
    badge: Presence,
}

impl Default for CountMotion {
    fn default() -> Self {
        Self::new()
    }
}

impl CountMotion {
    /// Takes whatever count it is first drawn with, with no motion.
    #[must_use]
    pub fn new() -> Self {
        Self {
            seen: Rc::default(),
            number: Transition::new(),
            badge: Presence::settled(),
        }
    }

    /// Notes `count` at `now`: how the number changes.
    fn note(&self, count: u32, now: Instant, debounce: Option<Duration>) -> Change {
        let mut seen = self.seen.get();
        let change = match seen.count {
            Some(was) if was == count => return Change::Same,
            // Appearing: the badge fades in, the number with it; going: at once.
            None | Some(0) => Change::AtOnce,
            Some(_) if count == 0 => Change::AtOnce,
            Some(_)
                if debounce.is_some_and(|quiet| {
                    seen.changed
                        .is_some_and(|at| now.saturating_duration_since(at) < quiet)
                }) =>
            {
                Change::AtOnce
            }
            Some(_) => Change::Fade,
        };
        seen.before = (change == Change::Fade).then_some(seen.count).flatten();
        // The first count it is drawn with is no change.
        seen.changed = seen.count.map(|_| now);
        seen.count = Some(count);
        self.seen.set(seen);
        change
    }

    fn restart(&self, change: Change) {
        match change {
            Change::Fade => self.number.jump_to(0.0),
            Change::AtOnce => self.number.jump_to(1.0),
            Change::Same => {}
        }
    }

    fn frame(&self, count: u32, number: f32, shown: f32) -> CountFrame {
        let opacity = number.clamp(0.0, 1.0);
        let leaving = self
            .seen
            .get()
            .before
            .filter(|_| opacity < 1.0)
            .map(|before| (before, 1.0 - opacity));
        CountFrame {
            count,
            opacity,
            leaving,
            shown,
        }
    }

    /// The count `count` this frame, under `rule`, while rendering: a frame is asked for while
    /// it changes, and the cost budget is checked.
    pub fn sample(
        &self,
        count: u32,
        rule: CountRule,
        window: &mut Window,
        cx: &mut App,
    ) -> CountFrame {
        let (fade, appear, debounce) = rule.policies(&cx.theme().motion);
        let now = cx.background_executor().now();
        self.restart(self.note(count, now, debounce));
        let number = self.number.sample(1.0, &fade, window, cx).value;
        let shown = match rule {
            CountRule::Badge => self.badge.sample(count > 0, &appear, window, cx).opacity(),
            CountRule::Pill | CountRule::Reaction => 1.0,
        };
        self.frame(count, number, shown)
    }

    /// [`Self::sample`] at `now` under `motion`, with no window: no frame, no budget (tests).
    #[must_use]
    pub fn sample_at(
        &self,
        count: u32,
        rule: CountRule,
        motion: &Motion,
        now: Instant,
        reduce_motion: bool,
    ) -> CountFrame {
        let (fade, appear, debounce) = rule.policies(motion);
        self.restart(self.note(count, now, debounce));
        let number = self.number.sample_at(1.0, &fade, now, reduce_motion).value;
        let shown = match rule {
            CountRule::Badge => self
                .badge
                .sample_at(count > 0, &appear, now, reduce_motion)
                .opacity(),
            CountRule::Pill | CountRule::Reaction => 1.0,
        };
        self.frame(count, number, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    fn motion() -> Motion {
        Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0).motion
    }

    #[test]
    fn the_first_count_is_simply_there() {
        let m = motion();
        let count = CountMotion::new();
        let now = Instant::now();
        let frame = count.sample_at(3, CountRule::Badge, &m, now, false);
        assert_eq!(
            (frame.opacity, frame.leaving, frame.shown),
            (1.0, None, 1.0)
        );
    }

    #[test]
    fn a_badge_fades_in_when_it_appears_and_goes_at_once() {
        let m = motion();
        let count = CountMotion::new();
        let now = Instant::now();
        let _ = count.sample_at(0, CountRule::Badge, &m, now, false);
        let appearing = count.sample_at(2, CountRule::Badge, &m, now, false);
        assert!(appearing.shown < 1.0, "it fades in: {appearing:?}");
        let later = now + m.duration.micro.enter * 2;
        assert_eq!(
            count.sample_at(2, CountRule::Badge, &m, later, false).shown,
            1.0
        );
        let read = count.sample_at(0, CountRule::Badge, &m, later, false);
        assert_eq!(read.shown, 0.0, "read: gone at once");
    }

    #[test]
    fn a_new_count_cross_fades_unless_it_changed_within_the_debounce() {
        let m = motion();
        let count = CountMotion::new();
        let start = Instant::now();
        let _ = count.sample_at(9, CountRule::Badge, &m, start, false);
        let first = start + m.rules.badge_debounce * 2;
        let frame = count.sample_at(10, CountRule::Badge, &m, first, false);
        assert_eq!(frame.count, 10);
        let (before, fading) = frame.leaving.expect("the old number fades out");
        assert_eq!(before, 9);
        assert!(
            (fading + frame.opacity - 1.0).abs() < 1e-6,
            "in the same place"
        );
        let busy = first + m.rules.badge_debounce / 2;
        let frame = count.sample_at(11, CountRule::Badge, &m, busy, false);
        assert_eq!((frame.opacity, frame.leaving), (1.0, None), "busy: at once");
    }

    #[test]
    fn the_pills_count_always_cross_fades_and_reduce_motion_never_does() {
        let m = motion();
        let pill = CountMotion::new();
        let now = Instant::now();
        let _ = pill.sample_at(1, CountRule::Pill, &m, now, false);
        let frame = pill.sample_at(2, CountRule::Pill, &m, now, false);
        assert_eq!(frame.leaving.map(|(n, _)| n), Some(1));
        let frame = pill.sample_at(3, CountRule::Pill, &m, now, false);
        assert_eq!(
            frame.leaving.map(|(n, _)| n),
            Some(2),
            "no debounce for the pill"
        );
        let reduced = CountMotion::new();
        let _ = reduced.sample_at(1, CountRule::Pill, &m, now, true);
        let frame = reduced.sample_at(2, CountRule::Pill, &m, now, true);
        assert_eq!((frame.opacity, frame.leaving), (1.0, None));
        let badge = CountMotion::new();
        let _ = badge.sample_at(0, CountRule::Badge, &m, now, true);
        assert_eq!(
            badge.sample_at(4, CountRule::Badge, &m, now, true).shown,
            1.0
        );
    }
}
