//! The places of one window's emoji clock (docs/04 §8.8.3): at most `emoji-max-playing` plays
//! at once. When a ninth would start, one under the pointer, the keyboard's or your own new
//! reaction takes the place of the oldest play started by someone else's action (which goes to
//! its rest frame at once); any other ninth shows its still and doesn't play later. If another
//! emoji started playing for someone else's action within the last second, someone else's new
//! play is refused too (row 30's rule), so a busy channel stays calm.
//!
//! Pure: the clock ([`super::clock`]) holds one per window and calls it at paint and at ticks.

use std::time::{Duration, Instant};

use gpui::EntityId;

use super::play::Cause;

/// One play holding a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    /// The [`super::Playback`]'s id.
    id: u64,
    cause: Cause,
    started: Instant,
    /// The leaf view drawing it, redrawn at its rest frame if its place is taken.
    view: EntityId,
    /// The tick it was last painted in.
    seen: u64,
}

/// The window's limits: `emoji-max-playing`, and the quiet between plays for someone else's
/// actions (`arrival-tint-quiet`, row 30's second).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rules {
    pub cap: usize,
    pub calm: Duration,
}

/// What [`Places::admit`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admit {
    /// It holds a place (it may have had one already).
    Yes,
    /// It took the place of play `id`, drawn by `view`, which is cut off.
    Displaced { id: u64, view: EntityId },
    /// Full, or calm: its still.
    No,
}

/// The plays holding places in one window.
#[derive(Debug, Default)]
pub(crate) struct Places {
    list: Vec<Place>,
    /// When a play for someone else's action last started.
    last_others: Option<Instant>,
}

impl Places {
    pub(crate) fn holds(&self, id: u64) -> bool {
        self.list.iter().any(|p| p.id == id)
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Asks for a place for play `id` (`cause`, drawn by `view`) at `now`, in tick `tick`.
    pub(crate) fn admit(
        &mut self,
        id: u64,
        cause: Cause,
        view: EntityId,
        now: Instant,
        rules: Rules,
        tick: u64,
    ) -> Admit {
        let Rules { cap, calm } = rules;
        if self.holds(id) {
            return Admit::Yes;
        }
        if cause == Cause::Others
            && self
                .last_others
                .is_some_and(|at| now.saturating_duration_since(at) < calm)
        {
            return Admit::No;
        }
        let place = Place {
            id,
            cause,
            started: now,
            view,
            seen: tick,
        };
        if self.list.len() < cap {
            self.list.push(place);
            if cause == Cause::Others {
                self.last_others = Some(now);
            }
            return Admit::Yes;
        }
        if !cause.displaces() {
            return Admit::No;
        }
        let oldest = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, p)| p.cause == Cause::Others)
            .min_by_key(|(_, p)| p.started)
            .map(|(i, _)| i);
        match oldest {
            Some(i) => {
                let cut = std::mem::replace(&mut self.list[i], place);
                Admit::Displaced {
                    id: cut.id,
                    view: cut.view,
                }
            }
            None => Admit::No,
        }
    }

    /// Play `id` was painted in tick `tick`.
    pub(crate) fn seen(&mut self, id: u64, tick: u64) {
        if let Some(p) = self.list.iter_mut().find(|p| p.id == id) {
            p.seen = tick;
        }
    }

    /// Play `id` ended: its place is free.
    pub(crate) fn release(&mut self, id: u64) {
        self.list.retain(|p| p.id != id);
    }

    /// At tick `tick`: frees the places of plays not painted since the tick before (scrolled
    /// away, their pane hidden) and returns their views.
    pub(crate) fn sweep(&mut self, tick: u64) -> Vec<EntityId> {
        let mut gone = Vec::new();
        self.list.retain(|p| {
            let kept = p.seen.saturating_add(1) >= tick;
            if !kept {
                gone.push(p.view);
            }
            kept
        });
        gone
    }

    /// Every place freed (the clock paused); returns their views, to paint at rest.
    pub(crate) fn clear(&mut self) -> Vec<EntityId> {
        self.list.drain(..).map(|p| p.view).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext};

    struct Nothing;

    fn views(cx: &mut TestAppContext, n: usize) -> Vec<EntityId> {
        (0..n).map(|_| cx.new(|_| Nothing).entity_id()).collect()
    }

    const CAP: usize = 8;

    fn rules(calm: Duration) -> Rules {
        Rules { cap: CAP, calm }
    }

    #[gpui::test]
    fn a_ninth_from_someone_else_shows_its_still(cx: &mut TestAppContext) {
        let v = views(cx, 10);
        let mut places = Places::default();
        let t0 = Instant::now();
        for i in 0..8u32 {
            let at = t0 + Duration::from_secs(2) * i;
            let admit = places.admit(
                i.into(),
                Cause::Mine,
                v[i as usize],
                at,
                rules(Duration::ZERO),
                0,
            );
            assert_eq!(admit, Admit::Yes);
        }
        let ninth = places.admit(8, Cause::Others, v[8], t0, rules(Duration::ZERO), 0);
        assert_eq!(ninth, Admit::No, "someone else's never takes a place");
        let pointer = places.admit(9, Cause::Pointer, v[9], t0, rules(Duration::ZERO), 0);
        assert_eq!(
            pointer,
            Admit::No,
            "no play from someone else to take the place of"
        );
        assert_eq!(places.len(), CAP);
    }

    #[gpui::test]
    fn the_pointer_takes_the_place_of_the_oldest_play_from_someone_else(cx: &mut TestAppContext) {
        let v = views(cx, 10);
        let mut places = Places::default();
        let t0 = Instant::now();
        let calm = Duration::from_secs(1);
        for i in 0..8u64 {
            let at = t0 + calm * (i as u32 + 1) * 2;
            let cause = if i % 2 == 0 {
                Cause::Others
            } else {
                Cause::Mine
            };
            assert_eq!(
                places.admit(i, cause, v[i as usize], at, rules(calm), 0),
                Admit::Yes
            );
        }
        let later = t0 + calm * 40;
        let admit = places.admit(9, Cause::Pointer, v[9], later, rules(calm), 0);
        assert_eq!(
            admit,
            Admit::Displaced { id: 0, view: v[0] },
            "the oldest from someone else"
        );
        assert!(!places.holds(0) && places.holds(9));
    }

    #[gpui::test]
    fn someone_elses_plays_keep_a_second_apart(cx: &mut TestAppContext) {
        let v = views(cx, 3);
        let mut places = Places::default();
        let t0 = Instant::now();
        let calm = Duration::from_secs(1);
        assert_eq!(
            places.admit(1, Cause::Others, v[0], t0, rules(calm), 0),
            Admit::Yes
        );
        let soon = t0 + calm / 2;
        assert_eq!(
            places.admit(2, Cause::Others, v[1], soon, rules(calm), 0),
            Admit::No
        );
        assert_eq!(
            places.admit(3, Cause::Mine, v[2], soon, rules(calm), 0),
            Admit::Yes,
            "yours plays"
        );
    }

    #[gpui::test]
    fn a_play_not_painted_for_a_tick_loses_its_place(cx: &mut TestAppContext) {
        let v = views(cx, 2);
        let mut places = Places::default();
        let t0 = Instant::now();
        let _ = places.admit(1, Cause::Mine, v[0], t0, rules(Duration::ZERO), 0);
        let _ = places.admit(2, Cause::Mine, v[1], t0, rules(Duration::ZERO), 0);
        places.seen(1, 1);
        assert!(
            places.sweep(1).is_empty(),
            "both painted within the last tick"
        );
        places.seen(1, 2);
        assert_eq!(places.sweep(2), [v[1]], "not painted since tick 0");
        assert!(places.holds(1) && !places.holds(2));
        assert_eq!(places.clear(), [v[0]]);
        assert!(places.is_empty());
    }
}
