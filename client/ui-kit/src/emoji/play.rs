//! Playback of one animated emoji in one place (docs/04 §8.8.3 "When"), owned by the caller and
//! keyed by message and emoji (§7.1 rule 9), so a virtualised row that scrolls back doesn't
//! replay. One play is one full cycle from the rest frame round to it: once at a moment (your
//! reaction, someone else's new chip, a jumbo message arriving) or on keyboard focus, in a loop
//! while the pointer rests on it, starting no new cycle once it has rested `emoji-hover-max`.
//!
//! Pure: [`Playback`] is sampled at paint time by the emoji's own leaf view, which asks the
//! window's [`super::clock`] for a place first. Nothing here asks for frames.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::EntityId;

/// How a play runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayMode {
    /// One cycle.
    Once,
    /// Cycles while the pointer rests on it (no new cycle after `emoji-hover-max`); when it
    /// leaves, the cycle it is in finishes.
    WhileHovered,
}

/// Why a play starts: at the cap, the first three take the place of the oldest play started by
/// someone else's action; someone else's never takes a place (§8.8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cause {
    /// Someone else's action (their new reaction chip, their jumbo message).
    Others,
    /// Your own new reaction or jumbo message.
    Mine,
    /// Keyboard focus reached it.
    Keyboard,
    /// The pointer rests on it.
    Pointer,
}

impl Cause {
    /// Takes the place of the oldest play from someone else's action when the window is full.
    #[must_use]
    pub const fn displaces(self) -> bool {
        !matches!(self, Self::Others)
    }
}

/// What to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// The rest frame (the still).
    Rest,
    /// Cell `n` of the emoji's sprite sheet (cell 0 is the rest frame).
    Cell(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    started: Instant,
    cause: Cause,
    mode: PlayMode,
}

#[derive(Debug, Clone, Copy, Default)]
struct State {
    /// A play asked for at a moment, not started yet.
    asked: Option<(Cause, PlayMode, Instant)>,
    run: Option<Run>,
    /// The pointer rests on it, since then (counted afresh after a pause).
    hovered: Option<Option<Instant>>,
    /// The pointer left: since when it had rested, and when it left (the cycle running then
    /// finishes).
    left: Option<(Option<Instant>, Instant)>,
    /// A hover loop ended (rested `emoji-hover-max`, or refused): no new loop until the pointer
    /// leaves and comes back.
    rested: bool,
    focused: bool,
    /// The leaf view that drew it last, redrawn when the pointer comes or goes.
    view: Option<EntityId>,
    /// The centre pixel of what was painted for it last (tests).
    #[cfg(feature = "test-support")]
    painted: Option<[u8; 4]>,
}

/// Caller-owned playback of one emoji in one place. Clones share it.
#[derive(Debug, Clone)]
pub struct Playback {
    id: u64,
    state: Rc<Cell<State>>,
}

impl Default for Playback {
    fn default() -> Self {
        Self::new()
    }
}

impl Playback {
    /// Resting, with nothing asked.
    #[must_use]
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            state: Rc::default(),
        }
    }

    /// Who it is to the clock (clones are the same).
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    fn edit<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.state.get();
        let out = f(&mut state);
        self.state.set(state);
        out
    }

    /// Plays one cycle for `cause` at `now` (a moment: a reaction added, a message arriving).
    /// Does nothing while it plays already.
    pub fn play(&self, cause: Cause, now: Instant) {
        self.edit(|s| {
            if s.run.is_none() {
                s.asked = Some((cause, PlayMode::Once, now));
            }
        });
    }

    /// The pointer came onto it (`true`) or left, at `now`. Returns the view to redraw.
    pub fn hover(&self, on: bool, now: Instant) -> Option<EntityId> {
        self.edit(|s| {
            if on && s.hovered.is_none() {
                s.hovered = Some(Some(now));
                s.left = None;
                s.rested = false;
                if let Some(run) = s.run.as_mut() {
                    run.mode = PlayMode::WhileHovered;
                }
            } else if !on && let Some(since) = s.hovered.take() {
                s.left = Some((since, now));
            }
            s.view
        })
    }

    /// Keyboard focus is on it: reaching it plays once; staying doesn't replay.
    pub fn focus(&self, on: bool, now: Instant) {
        self.edit(|s| {
            if on && !s.focused && s.run.is_none() {
                s.asked = Some((Cause::Keyboard, PlayMode::Once, now));
            }
            s.focused = on;
        });
    }

    /// A play was asked for (a moment) and hasn't started yet.
    #[must_use]
    pub fn is_asked(&self) -> bool {
        self.state.get().asked.is_some()
    }

    /// Playing now.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.state.get().run.is_some()
    }

    /// Notes the leaf view that draws it.
    pub(crate) fn drawn_by(&self, view: EntityId) {
        self.edit(|s| s.view = Some(view));
    }

    /// Notes the centre pixel of what was painted for it (`None`: nothing yet).
    #[cfg(feature = "test-support")]
    pub(crate) fn note_painted(&self, pixel: Option<[u8; 4]>) {
        self.edit(|s| s.painted = pixel);
    }

    /// The centre pixel of what was painted for it last, straight RGBA: with
    /// [`super::TestArt`], which picture and which frame (tests).
    #[cfg(feature = "test-support")]
    #[must_use]
    pub fn painted(&self) -> Option<[u8; 4]> {
        self.state.get().painted
    }

    /// The play it wants to start, if any: one asked for within `life` (`emoji-ask-max`: its
    /// art may be on its way, or its row not drawn yet; a moment missed never plays later), or
    /// a hover loop.
    pub(crate) fn wants(&self, now: Instant, life: Duration) -> Option<(Cause, PlayMode)> {
        self.edit(|s| {
            if s.run.is_some() {
                return None;
            }
            if let Some((cause, mode, at)) = s.asked {
                if now.saturating_duration_since(at) <= life {
                    return Some((cause, mode));
                }
                s.asked = None;
            }
            (s.hovered.is_some() && !s.rested).then_some((Cause::Pointer, PlayMode::WhileHovered))
        })
    }

    /// Its play starts now: cell 0 is drawn this frame.
    pub(crate) fn start(&self, cause: Cause, mode: PlayMode, now: Instant) {
        self.edit(|s| {
            s.asked = None;
            if let Some(since) = s.hovered.as_mut()
                && since.is_none()
            {
                *since = Some(now);
            }
            s.run = Some(Run {
                started: now,
                cause,
                mode,
            });
        });
    }

    /// The play it wants can't start (the window is full, or the one-second calm rule): it
    /// shows its still and doesn't play later.
    pub(crate) fn refuse(&self) {
        self.edit(|s| {
            s.asked = None;
            if s.hovered.is_some() {
                s.rested = true;
            }
        });
    }

    /// Its play was cut off (scrolled away, or its place taken): dropped, at its rest frame.
    pub(crate) fn cut(&self) {
        self.edit(|s| {
            s.run = None;
            s.asked = None;
            if s.hovered.is_some() {
                s.rested = true;
            }
        });
    }

    /// The clock paused (the window hidden or unfocused, reduce motion, the switch): a play is
    /// dropped; a hover loop starts again from its rest frame when the clock resumes, with
    /// `emoji-hover-max` counted afresh.
    pub(crate) fn pause(&self) {
        self.edit(|s| {
            s.run = None;
            s.asked = None;
            s.left = None;
            if let Some(since) = s.hovered.as_mut() {
                *since = None;
            }
        });
    }

    /// The frame at `now` of a clip of `cells` cells at `fps`. A play that has ended (one cycle
    /// done; a hover loop whose pointer left, or that rested `hover_max`, at the end of its
    /// cycle) returns to rest. Returns the frame and whether it still plays.
    pub(crate) fn sample(
        &self,
        now: Instant,
        cells: u32,
        fps: f32,
        hover_max: Duration,
    ) -> (Frame, bool) {
        self.edit(|s| {
            let Some(run) = s.run else {
                return (Frame::Rest, false);
            };
            if cells == 0 || fps <= 0.0 {
                s.run = None;
                return (Frame::Rest, false);
            }
            let elapsed = now.saturating_duration_since(run.started).as_secs_f32() * fps;
            let step = elapsed.floor() as u64;
            let cycle = step / u64::from(cells);
            let cell = (step % u64::from(cells)) as u32;
            let period = Duration::from_secs_f32(cells as f32 / fps);
            let more = match run.mode {
                PlayMode::Once => cycle == 0,
                PlayMode::WhileHovered => {
                    cycle == 0 || {
                        // This cycle started at `started + cycle × period`: only if the
                        // pointer was still there then, and before it had rested `hover_max`.
                        let began = run.started + period * (cycle as u32);
                        let (since, left) = match (s.hovered, s.left) {
                            (Some(since), _) => (since, None),
                            (None, Some((since, left))) => (since, Some(left)),
                            (None, None) => (None, None),
                        };
                        since.is_some_and(|since| began < since + hover_max)
                            && left.is_none_or(|left| began < left)
                    }
                }
            };
            if more {
                (Frame::Cell(cell), true)
            } else {
                s.run = None;
                if run.mode == PlayMode::WhileHovered && s.hovered.is_some() {
                    s.rested = true;
                }
                (Frame::Rest, false)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: f32 = 30.0;
    /// `emoji-ask-max`.
    const ASK: Duration = Duration::from_secs(1);

    fn at(start: Instant, frames: f32) -> Instant {
        start + Duration::from_secs_f32(frames / FPS)
    }

    #[test]
    fn a_play_once_runs_one_cycle_from_rest_to_rest() {
        let p = Playback::new();
        let t0 = Instant::now();
        p.play(Cause::Mine, t0);
        assert_eq!(p.wants(t0, ASK), Some((Cause::Mine, PlayMode::Once)));
        p.start(Cause::Mine, PlayMode::Once, t0);
        let hover_max = Duration::from_secs_f32(150.0 / FPS);
        assert_eq!(p.sample(t0, 10, FPS, hover_max), (Frame::Cell(0), true));
        assert_eq!(
            p.sample(at(t0, 4.5), 10, FPS, hover_max),
            (Frame::Cell(4), true)
        );
        assert_eq!(
            p.sample(at(t0, 10.5), 10, FPS, hover_max),
            (Frame::Rest, false)
        );
        assert!(!p.is_playing());
        assert_eq!(p.wants(at(t0, 11.0), ASK), None, "it doesn't replay");
    }

    #[test]
    fn a_missed_moment_never_plays_later() {
        let p = Playback::new();
        let t0 = Instant::now();
        p.play(Cause::Others, t0);
        assert_eq!(p.wants(at(t0, 31.0), ASK), None);
        p.play(Cause::Others, t0);
        p.refuse();
        assert_eq!(
            p.wants(t0, ASK),
            None,
            "refused: its still, and no play later"
        );
    }

    #[test]
    fn a_hover_loop_starts_no_cycle_after_hover_max_and_rests_until_the_pointer_returns() {
        let p = Playback::new();
        let t0 = Instant::now();
        let hover_max = Duration::from_secs_f32(25.0 / FPS);
        let _ = p.hover(true, t0);
        assert_eq!(
            p.wants(t0, ASK),
            Some((Cause::Pointer, PlayMode::WhileHovered))
        );
        p.start(Cause::Pointer, PlayMode::WhileHovered, t0);
        // Cycles of 10: the third starts at frame 20 (< 25), the fourth at 30 (≥ 25).
        assert_eq!(
            p.sample(at(t0, 25.5), 10, FPS, hover_max),
            (Frame::Cell(5), true)
        );
        assert_eq!(
            p.sample(at(t0, 30.5), 10, FPS, hover_max),
            (Frame::Rest, false)
        );
        assert_eq!(
            p.wants(at(t0, 31.0), ASK),
            None,
            "rests while the pointer stays"
        );
        let _ = p.hover(false, at(t0, 32.0));
        let _ = p.hover(true, at(t0, 33.0));
        assert!(
            p.wants(at(t0, 33.0), ASK).is_some(),
            "back again: a new loop"
        );
    }

    #[test]
    fn leaving_finishes_the_cycle_it_is_in() {
        let p = Playback::new();
        let t0 = Instant::now();
        let hover_max = Duration::from_secs_f32(100.0 / FPS);
        let _ = p.hover(true, t0);
        p.start(Cause::Pointer, PlayMode::WhileHovered, t0);
        let _ = p.hover(false, at(t0, 13.0));
        assert_eq!(
            p.sample(at(t0, 15.5), 10, FPS, hover_max),
            (Frame::Cell(5), true)
        );
        assert_eq!(
            p.sample(at(t0, 20.5), 10, FPS, hover_max),
            (Frame::Rest, false)
        );
    }

    #[test]
    fn keyboard_focus_plays_once_per_arrival_and_a_pause_restarts_hover_afresh() {
        let p = Playback::new();
        let t0 = Instant::now();
        p.focus(true, t0);
        assert_eq!(p.wants(t0, ASK), Some((Cause::Keyboard, PlayMode::Once)));
        p.start(Cause::Keyboard, PlayMode::Once, t0);
        p.focus(true, t0);
        let _ = p.sample(at(t0, 12.0), 10, FPS, Duration::ZERO);
        assert_eq!(p.wants(at(t0, 12.0), ASK), None, "staying doesn't replay");

        let q = Playback::new();
        let _ = q.hover(true, t0);
        q.start(Cause::Pointer, PlayMode::WhileHovered, t0);
        q.pause();
        assert!(!q.is_playing(), "paused: at rest");
        assert!(
            q.wants(at(t0, 100.0), ASK).is_some(),
            "resumes while the pointer stays"
        );
        q.start(Cause::Pointer, PlayMode::WhileHovered, at(t0, 100.0));
        let hover_max = Duration::from_secs_f32(15.0 / FPS);
        let frame = q.sample(at(t0, 112.0), 10, FPS, hover_max).0;
        assert_eq!(frame, Frame::Cell(2), "hover-max counted from the resume");
    }
}
