//! The list-owned fades (docs/04 §7.3): rows that arrive fade in (rows 25 and 30) and rows
//! that are deleted fade out (row 35). Each is a caller-owned [`Presence`] kept here by the
//! row's **loaded index**, like the rows drawn, so it moves with its row through every
//! splice and prepend and is untouched when the owner only recounts the unloaded rows
//! ([`super::VirtualList::set_unloaded`]). It is sampled on the row while it draws, so only the
//! list's frame runs (Row cost; the other rows are reused where they are cached views), a row
//! scrolled out and back doesn't replay, and nothing moves: room is made at once, and a deleted
//! row's gap closes at once when its fade ends.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Window};

use super::drawn::shift;
use crate::motion::{Phase, Presence, PresencePolicy};

/// What a row's fade says while it draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Fade {
    /// Drawn as usual.
    Shown,
    /// Drawn at this opacity.
    Partly(f32),
    /// Its fade out has ended: draw nothing (the gap closes) and take it out.
    Gone,
}

/// A row fading in: its presence, when it arrived, and whether it has drawn since.
#[derive(Debug, Clone)]
struct Arrival {
    presence: Presence,
    since: Instant,
    drawn: bool,
}

/// Fading rows by loaded index. Clones share them (the row renderer holds one).
#[derive(Debug, Clone, Default)]
pub(super) struct Fades {
    arriving: Rc<RefCell<BTreeMap<usize, Arrival>>>,
    leaving: Rc<RefCell<BTreeMap<usize, Presence>>>,
}

fn shifted<T>(map: &RefCell<BTreeMap<usize, T>>, removed: &Range<usize>, added: usize) {
    let moved = std::mem::take(&mut *map.borrow_mut())
        .into_iter()
        .filter_map(|(ix, fade)| shift(ix, removed, added).map(|ix| (ix, fade)))
        .collect();
    *map.borrow_mut() = moved;
}

/// How long an arrival waits to draw before it is dropped: its whole fade, either form. An
/// owner keeping its own moments for rows that arrive drops them after the same wait.
#[must_use]
pub fn arrival_window(policy: &PresencePolicy) -> Duration {
    let full = policy.enter.delay + policy.enter.duration;
    let reduced = policy.reduced_enter.timing();
    full.max(reduced.delay + reduced.duration)
}

impl Fades {
    /// Rows at loaded indices `rows` came in at `now`: each fades in from when it first draws.
    pub fn arrive(&self, rows: Range<usize>, now: Instant) {
        let mut arriving = self.arriving.borrow_mut();
        for ix in rows {
            arriving.insert(
                ix,
                Arrival {
                    presence: Presence::new(),
                    since: now,
                    drawn: false,
                },
            );
        }
    }

    /// Arrivals that never drew within `window` of arriving are dropped, so a row scrolled into
    /// view later is simply there: nothing catches up (§7.4).
    pub fn expire(&self, now: Instant, window: Duration) {
        self.arriving
            .borrow_mut()
            .retain(|_, a| a.drawn || now.saturating_duration_since(a.since) <= window);
    }

    /// The row at `ix` starts to fade out from where it is (`present` now).
    pub fn leave(&self, ix: usize, presence: Presence) {
        self.arriving.borrow_mut().remove(&ix);
        self.leaving.borrow_mut().insert(ix, presence);
    }

    #[must_use]
    pub fn is_leaving(&self, ix: usize) -> bool {
        self.leaving.borrow().contains_key(&ix)
    }

    /// The loaded indices fading out, oldest first.
    #[must_use]
    pub fn leaving(&self) -> Vec<usize> {
        self.leaving.borrow().keys().copied().collect()
    }

    /// The rows at `removed` were replaced by `added` rows (a prepend is `0..0`): fades after
    /// them move with their rows; fades of replaced rows are dropped.
    pub fn splice(&self, removed: &Range<usize>, added: usize) {
        shifted(&self.arriving, removed, added);
        shifted(&self.leaving, removed, added);
    }

    pub fn clear(&self) {
        self.arriving.borrow_mut().clear();
        self.leaving.borrow_mut().clear();
    }

    /// Samples the row at `ix` while it draws (asking for frames while it fades). An arrival
    /// that has ended is dropped, so the maps hold only rows still fading.
    pub fn sample(
        &self,
        ix: usize,
        arrival: &PresencePolicy,
        removal: &PresencePolicy,
        window: &mut Window,
        cx: &mut App,
    ) -> Fade {
        let leaving = self.leaving.borrow().get(&ix).cloned();
        if let Some(presence) = leaving {
            let sample = presence.sample(false, removal, window, cx);
            return if sample.should_render() {
                Fade::Partly(sample.opacity())
            } else {
                Fade::Gone
            };
        }
        let presence = {
            let mut arriving = self.arriving.borrow_mut();
            let Some(entry) = arriving.get_mut(&ix) else {
                return Fade::Shown;
            };
            entry.drawn = true;
            entry.presence.clone()
        };
        let sample = presence.sample(true, arrival, window, cx);
        if sample.phase == Phase::Present {
            self.arriving.borrow_mut().remove(&ix);
            return Fade::Shown;
        }
        Fade::Partly(sample.opacity())
    }
}
