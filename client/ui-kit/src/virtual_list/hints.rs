//! Height estimates for rows not laid out yet (docs/04 §9.6): GPUI counts a row it has never
//! measured at its size hint, or at zero without one, so the list gives such rows the mean
//! height of the rows drawn and the scrollbar is near right before they are measured.
//!
//! What it costs, and when it is paid:
//!
//! - GPUI takes one hint for every row (`ListState::with_uniform_item_height`), and that call
//!   also turns each row already measured back into a hinted one (keeping its height as the
//!   hint). Rows on screen are laid out every frame anyway; rows in the overdraw that were
//!   measured are laid out once more the next time the list draws (up to `list_overdraw` either
//!   side). So the list hints only when it must: when rows without a hint arrive in number
//!   ([`HINT_AFTER`] or more: a page of history, a large splice; a few rows pushed while
//!   scrolled up count at zero until drawn, which the bar barely shows), or when the width
//!   changed (GPUI forgets every height then, and those rows are measured again anyway).
//! - The hint is given after the list's layout, in the same frame (the scrollbar, painted
//!   after, already counts it), so it never costs a render of its own: opening a channel draws
//!   once.
//! - A moved mean is no reason to hint again: GPUI keeps a row's hint once it has one, so a new
//!   mean would only reach rows without one.
//! - [`super::VirtualList::reset`] gives every row the last estimate as it resets (nothing is
//!   measured then, so nothing is laid out twice). There is no seed before the first frame:
//!   GPUI forgets every hint on its first layout (it has no width before), so the first frame's
//!   rows give the first estimate.

use std::cell::Cell;

use gpui::{ListState, Pixels};

use super::drawn::Frame;

/// Fewer rows than this without a hint count at zero until they are drawn.
pub(super) const HINT_AFTER: usize = 8;

/// The list's estimate bookkeeping, shared with the after-layout check.
#[derive(Debug, Default)]
pub(super) struct Hints {
    /// Rows added since the last hint that have none (GPUI gives a spliced row no height).
    unhinted: Cell<usize>,
    /// The width the hints were given at.
    width: Cell<Option<Pixels>>,
    /// The last estimate given.
    last: Cell<Option<Pixels>>,
}

impl Hints {
    /// `rows` rows without a hint were added.
    pub fn added(&self, rows: usize) {
        self.unhinted.set(self.unhinted.get().saturating_add(rows));
    }

    /// After the list laid out this frame (`frame` holds its rows): gives every row without a
    /// height the mean of the rows drawn, if rows arrived in number or the width changed.
    /// Returns whether it did.
    pub fn apply(&self, state: &ListState, frame: &Frame) -> bool {
        let width = state.viewport_bounds().size.width;
        let width_changed = self.width.get() != Some(width);
        if !width_changed && self.unhinted.get() < HINT_AFTER {
            return false;
        }
        let Some(estimate) = frame.estimate() else {
            return false;
        };
        // A shared handle: this sets the list's own state.
        drop(state.clone().with_uniform_item_height(estimate));
        self.unhinted.set(0);
        self.width.set(Some(width));
        self.last.set(Some(estimate));
        true
    }

    /// Resets `state` to `count` rows, each counted at the last estimate (before the first
    /// frame there is none: they are hinted after it).
    pub fn reset(&self, state: &ListState, count: usize) {
        if let Some(estimate) = self.last.get() {
            state.reset_with_uniform_height(count, estimate);
            self.unhinted.set(0);
        } else {
            state.reset(count);
            self.unhinted.set(count);
        }
    }
}
