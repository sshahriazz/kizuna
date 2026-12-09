//! Playing an icon moment (docs/04 §8.6) from caller-owned state, like a
//! [`Transition`](super::Transition): keep a [`MomentPlayer`] with the row's or view's data, so
//! a row that scrolls out and back shows where the moment is (or its end), never a replay. It
//! counts its plays, books a leaf in the cost budget, asks for frames only while the icon moves
//! or its tint fades, and under reduce motion is the tint's sampler too: frames while the tint
//! fades, one timer across its hold.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Window};

use super::Wake;
use super::budget::{self, Owner};
use super::icon::{Moment, Pose, ReducedMoment, moment_tint};
use crate::theme::{ActiveTheme, Motion};
use crate::tokens::Bell;

/// One sample of a moment: the icon's pose, how far `accent-text` is mixed over its colour
/// (0: not at all; only under reduce motion), and whether it still changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MomentFrame {
    pub pose: Pose,
    pub tint: f32,
    pub moving: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Playing {
    /// At rest, at the last moment's end (or the plain icon).
    Rest(Option<Moment>),
    /// Starts on the next sample.
    Pending(Moment),
    Since {
        moment: Moment,
        started: Instant,
        /// Reduce motion as it started; a change mid-play ends it.
        reduced: bool,
    },
}

#[derive(Debug, Clone, Copy)]
struct State {
    playing: Playing,
    plays: u32,
}

/// Caller-owned state of one icon's moments. Clones share it.
#[derive(Debug, Clone)]
pub struct MomentPlayer {
    state: Rc<Cell<State>>,
    wake: Wake,
}

impl Default for MomentPlayer {
    fn default() -> Self {
        Self::at_rest(None)
    }
}

/// When the view should be drawn next.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Next {
    Nothing,
    Frame,
    At(Instant),
}

impl MomentPlayer {
    /// The plain icon, nothing played.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// At `moment`'s end without playing it: a disclosure that is already collapsed when it
    /// first appears.
    #[must_use]
    pub fn resting(moment: Moment) -> Self {
        Self::at_rest(Some(moment))
    }

    fn at_rest(moment: Option<Moment>) -> Self {
        Self {
            state: Rc::new(Cell::new(State {
                playing: Playing::Rest(moment),
                plays: 0,
            })),
            wake: Wake::new(),
        }
    }

    /// Plays `moment` from its start on the next sample. A play still running ends at once and
    /// this one starts from there (§7.1 rule 6: a chevron toggled back mid-turn turns back from
    /// its end).
    pub fn play(&self, moment: Moment) {
        let state = self.state.get();
        self.state.set(State {
            playing: Playing::Pending(moment),
            plays: state.plays.wrapping_add(1),
        });
    }

    /// How many times it has been played (the play number; never reset by scrolling).
    #[must_use]
    pub fn plays(&self) -> u32 {
        self.state.get().plays
    }

    /// Who this player is in the cost budget (clones are the same owner).
    #[must_use]
    pub fn owner(&self) -> Owner {
        Owner::of(&self.state)
    }

    /// The moment at `now`. Pure: no frame, no timer, no budget (see [`Self::sample`]).
    pub fn sample_at(&self, m: &Motion, bell: Bell, now: Instant, reduce: bool) -> MomentFrame {
        self.step(m, bell, now, reduce).0
    }

    /// [`Self::sample_at`] while rendering, with the theme's motion and `bell` variant: a frame
    /// while the icon moves or its tint fades, a timer across a tint's hold, and a play the
    /// leaf budget refuses drawn at its end. Each play keeps the player's one booking.
    pub fn sample(&self, window: &mut Window, cx: &mut App) -> MomentFrame {
        let now = cx.background_executor().now();
        let reduce = cx.reduce_motion();
        let theme = cx.theme();
        let (m, bell) = (theme.motion, theme.variants.bell);
        let (frame, next, started) = self.step(&m, bell, now, reduce);
        if let Some((moment, length)) = started {
            let admitted = now
                .checked_add(length)
                .is_some_and(|until| budget::admit(moment.cost(), self.owner(), until, window, cx));
            if !admitted {
                self.rest(Some(moment));
                return still(moment.end(&m, bell));
            }
        }
        match next {
            Next::Frame => window.request_animation_frame(),
            Next::At(at) => self.wake.at(at, window, cx),
            Next::Nothing => {}
        }
        frame
    }

    fn rest(&self, moment: Option<Moment>) {
        let state = self.state.get();
        self.state.set(State {
            playing: Playing::Rest(moment),
            ..state
        });
    }

    /// The frame at `now`, when to draw next, and the moment and length of a play that
    /// started on this sample.
    fn step(
        &self,
        m: &Motion,
        bell: Bell,
        now: Instant,
        reduce: bool,
    ) -> (MomentFrame, Next, Option<(Moment, Duration)>) {
        let (moment, started, reduced, fresh) = match self.state.get().playing {
            Playing::Rest(last) => {
                let pose = last.map_or(Pose::REST, |moment| moment.end(m, bell));
                return (still(pose), Next::Nothing, None);
            }
            Playing::Pending(moment) => (moment, now, reduce, true),
            Playing::Since {
                moment,
                started,
                reduced,
            } => (moment, started, reduced, false),
        };
        let end = moment.end(m, bell);
        let tints = moment.under_reduce() == ReducedMoment::Tint;
        // Zero times, reduce motion for a moment that is simply at its end, or reduce motion
        // changed mid-play: at its end at once.
        if moment.is_instant(m) || reduced != reduce || (reduce && !tints) {
            self.rest(Some(moment));
            return (still(end), Next::Nothing, None);
        }
        let elapsed = now.saturating_duration_since(started);
        let length = if reduce {
            tint_length(m)
        } else {
            moment.length(m)
        };
        let (frame, next) = if reduce {
            match moment_tint(m, elapsed) {
                Some(tint) => {
                    let fade = m.icon.duration_tint;
                    let hold_end = started + fade + m.icon.duration_tint_hold;
                    let holding = elapsed >= fade && now < hold_end;
                    let next = if holding {
                        Next::At(hold_end)
                    } else {
                        Next::Frame
                    };
                    let frame = MomentFrame {
                        pose: end,
                        tint,
                        moving: true,
                    };
                    (frame, next)
                }
                None => (still(end), Next::Nothing),
            }
        } else {
            match pose_at(moment, m, bell, elapsed) {
                Some(pose) => {
                    let frame = MomentFrame {
                        pose,
                        tint: 0.0,
                        moving: true,
                    };
                    (frame, Next::Frame)
                }
                None => (still(end), Next::Nothing),
            }
        };
        if frame.moving {
            let state = self.state.get();
            self.state.set(State {
                playing: Playing::Since {
                    moment,
                    started,
                    reduced,
                },
                ..state
            });
        } else {
            self.rest(Some(moment));
        }
        let begun = (fresh && frame.moving).then_some((moment, length));
        (frame, next, begun)
    }
}

/// The pose `elapsed` into a play, phase by phase; `None` once it is over.
fn pose_at(moment: Moment, m: &Motion, bell: Bell, elapsed: Duration) -> Option<Pose> {
    let mut left = elapsed;
    for (phase, timing) in moment.phases(m).iter().enumerate() {
        if left < timing.length() {
            let (t, _) = timing.at(left);
            return Some(moment.pose(m, bell, phase, t));
        }
        left -= timing.length();
    }
    None
}

/// The reduced tint's whole length: in, held, out.
fn tint_length(m: &Motion) -> Duration {
    let fade = m.icon.duration_tint;
    fade.saturating_add(m.icon.duration_tint_hold)
        .saturating_add(fade)
}

const fn still(pose: Pose) -> MomentFrame {
    MomentFrame {
        pose,
        tint: 0.0,
        moving: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::tokens::{Density, Identity, Variant};

    const MS: Duration = Duration::from_millis(1);

    fn motion() -> Motion {
        Theme::new(Identity::ALL[0], Variant::Light, Density::Comfortable, 1.0).motion
    }

    #[test]
    fn a_play_runs_once_and_rests_at_its_end() {
        let m = motion();
        let t0 = Instant::now();
        let player = MomentPlayer::new();
        assert_eq!(
            player.sample_at(&m, Bell::Swing, t0, false),
            still(Pose::REST)
        );
        player.play(Moment::Send);
        assert_eq!(player.plays(), 1);
        let first = player.sample_at(&m, Bell::Swing, t0, false);
        assert!(first.moving && first.tint == 0.0);
        let mid = player.sample_at(&m, Bell::Swing, t0 + m.duration.small.enter, false);
        assert!(
            mid.pose.translate.x > gpui::Pixels::ZERO,
            "out along its heading"
        );
        let over = t0 + Moment::Send.length(&m);
        assert_eq!(
            player.sample_at(&m, Bell::Swing, over, false),
            still(Pose::REST)
        );
    }

    #[test]
    fn a_row_scrolled_out_and_back_does_not_replay() {
        let m = motion();
        let t0 = Instant::now();
        let player = MomentPlayer::new();
        player.play(Moment::Check);
        player.sample_at(&m, Bell::Swing, t0, false);
        // The row is gone for a while; its data (and the player) is kept.
        let back = t0 + Moment::Check.length(&m) * 3;
        let frame = player.sample_at(&m, Bell::Swing, back, false);
        assert_eq!(
            frame,
            still(Moment::Check.end(&m, Bell::Swing)),
            "at its end"
        );
        assert_eq!(player.plays(), 1);
        // Mid-play, scrolling back shows where the moment is, not its start.
        player.play(Moment::Inbox);
        player.sample_at(&m, Bell::Swing, back, false);
        let later = player.sample_at(&m, Bell::Swing, back + m.duration.micro.enter, false);
        let fresh = MomentPlayer::new();
        fresh.play(Moment::Inbox);
        assert_ne!(later, fresh.sample_at(&m, Bell::Swing, back, false));
    }

    #[test]
    fn a_chevron_toggled_back_mid_turn_turns_back_from_its_end() {
        let m = motion();
        let t0 = Instant::now();
        let player = MomentPlayer::new();
        player.play(Moment::Chevron { collapse: true });
        player.sample_at(&m, Bell::Swing, t0, false);
        player.play(Moment::Chevron { collapse: false });
        let back = player.sample_at(&m, Bell::Swing, t0 + MS * 10, false);
        assert!(
            (back.pose.degrees - m.icon.turn).abs() < 1e-3,
            "from the collapsed end"
        );
        let collapsed = MomentPlayer::resting(Moment::Chevron { collapse: true });
        let frame = collapsed.sample_at(&m, Bell::Swing, t0, false);
        assert_eq!((frame.pose.degrees, frame.moving), (m.icon.turn, false));
    }

    #[test]
    fn under_reduce_motion_a_moving_moment_tints_and_others_are_at_their_end() {
        let m = motion();
        let t0 = Instant::now();
        let fade = m.icon.duration_tint;
        let hold = m.icon.duration_tint_hold;
        let player = MomentPlayer::new();
        player.play(Moment::Send);
        let (first, next, begun) = player.step(&m, Bell::Swing, t0, true);
        assert_eq!(
            (first.pose, first.moving),
            (Pose::REST, true),
            "never moves"
        );
        assert_eq!(next, Next::Frame, "the tint fades in on frames");
        assert_eq!(begun.map(|(_, len)| len), Some(fade * 2 + hold));
        let (held, next, _) = player.step(&m, Bell::Swing, t0 + fade + hold / 2, true);
        assert_eq!(held.tint, 1.0);
        assert_eq!(
            next,
            Next::At(t0 + fade + hold),
            "one timer across the hold"
        );
        let (out, next, _) = player.step(&m, Bell::Swing, t0 + fade * 2 + hold, true);
        assert_eq!((out, next), (still(Pose::REST), Next::Nothing));

        let check = MomentPlayer::new();
        check.play(Moment::Check);
        let frame = check.sample_at(&m, Bell::Swing, t0, true);
        assert_eq!(
            frame,
            still(Moment::Check.end(&m, Bell::Swing)),
            "appears at once"
        );
    }

    #[test]
    fn reduce_motion_turned_on_mid_play_ends_it_and_zeroed_motion_plays_nothing() {
        let m = motion();
        let t0 = Instant::now();
        let player = MomentPlayer::new();
        player.play(Moment::Inbox);
        player.sample_at(&m, Bell::Swing, t0, false);
        let frame = player.sample_at(&m, Bell::Swing, t0 + MS * 10, true);
        assert_eq!(frame, still(Pose::REST));

        let z = m.zeroed();
        for moment in [
            Moment::Send,
            Moment::bell(gpui::Pixels::ZERO),
            Moment::Check,
        ] {
            let player = MomentPlayer::new();
            player.play(moment);
            for reduce in [false, true] {
                let (frame, next, begun) = player.step(&z, Bell::Tick, t0, reduce);
                assert!(!frame.moving && next == Next::Nothing && begun.is_none());
                player.play(moment);
            }
        }
    }
}
