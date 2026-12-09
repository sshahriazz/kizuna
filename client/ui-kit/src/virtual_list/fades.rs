//! The list-owned fades (docs/04 §7.3): rows that arrive fade in (rows 25 and 30) and rows
//! that are deleted fade out (row 35). Each is a caller-owned [`Presence`] kept here by the
//! row's position in the whole set and sampled on the row while it draws, so only the list's
//! frame runs (Row cost; the other rows are reused where they are cached views), a row
//! scrolled out and back doesn't replay, and nothing moves: room is made at once, and a
//! deleted row's gap closes at once when its fade ends.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Window};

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

/// Fading rows by position. Clones share them (the row renderer holds one).
#[derive(Debug, Clone, Default)]
pub(super) struct Fades {
    arriving: Rc<RefCell<BTreeMap<usize, Presence>>>,
    leaving: Rc<RefCell<BTreeMap<usize, Presence>>>,
}

/// Where position `p` goes when the positions at `removed` are replaced by `added` rows.
fn moved(p: usize, removed: &Range<usize>, added: usize) -> Option<usize> {
    super::drawn::shift(p, removed, added)
}

fn shifted(
    map: &RefCell<BTreeMap<usize, Presence>>,
    removed: &Range<usize>,
    added: usize,
) -> BTreeMap<usize, Presence> {
    std::mem::take(&mut *map.borrow_mut())
        .into_iter()
        .filter_map(|(p, presence)| moved(p, removed, added).map(|p| (p, presence)))
        .collect()
}

impl Fades {
    /// Rows at `positions` came in: each fades in the first time it draws.
    pub fn arrive(&self, positions: Range<usize>) {
        let mut arriving = self.arriving.borrow_mut();
        for position in positions {
            arriving.insert(position, Presence::new());
        }
    }

    /// The row at `position` starts to fade out from where it is (`present` now).
    pub fn leave(&self, position: usize, presence: Presence) {
        self.arriving.borrow_mut().remove(&position);
        self.leaving.borrow_mut().insert(position, presence);
    }

    #[must_use]
    pub fn is_leaving(&self, position: usize) -> bool {
        self.leaving.borrow().contains_key(&position)
    }

    /// The positions fading out.
    #[must_use]
    pub fn leaving(&self) -> Vec<usize> {
        self.leaving.borrow().keys().copied().collect()
    }

    /// Stops tracking the row at `position` (taken out).
    pub fn forget(&self, position: usize) {
        self.arriving.borrow_mut().remove(&position);
        self.leaving.borrow_mut().remove(&position);
    }

    /// The positions at `removed` were replaced by `added` rows: fades after them move with
    /// their rows; fades of replaced rows are dropped.
    pub fn splice(&self, removed: &Range<usize>, added: usize) {
        let arriving = shifted(&self.arriving, removed, added);
        *self.arriving.borrow_mut() = arriving;
        let leaving = shifted(&self.leaving, removed, added);
        *self.leaving.borrow_mut() = leaving;
    }

    pub fn clear(&self) {
        self.arriving.borrow_mut().clear();
        self.leaving.borrow_mut().clear();
    }

    /// Samples the row at `position` while it draws (asking for frames while it fades). An
    /// arrival that has ended is dropped, so the map holds only rows still fading.
    pub fn sample(
        &self,
        position: usize,
        arrival: &PresencePolicy,
        removal: &PresencePolicy,
        window: &mut Window,
        cx: &mut App,
    ) -> Fade {
        let leaving = self.leaving.borrow().get(&position).cloned();
        if let Some(presence) = leaving {
            let sample = presence.sample(false, removal, window, cx);
            return if sample.should_render() {
                Fade::Partly(sample.opacity())
            } else {
                Fade::Gone
            };
        }
        let arriving = self.arriving.borrow().get(&position).cloned();
        let Some(presence) = arriving else {
            return Fade::Shown;
        };
        let sample = presence.sample(true, arrival, window, cx);
        if sample.phase == Phase::Present {
            self.arriving.borrow_mut().remove(&position);
            return Fade::Shown;
        }
        Fade::Partly(sample.opacity())
    }
}
