//! A row held hovered by a part of it drawn outside its plate (a message's hover toolbar, over
//! the row above): while the pointer is on that part, the row stays hovered, and the row under
//! the part (which blocks the pointer) isn't.
//!
//! The hold is known by the caller's key for the row and follows the row through edits
//! (splices, prepends, rows taken out). It goes when the part is left
//! ([`VirtualList::release_hover`], its own key only), when the row is replaced, deleted or
//! everything is reset, and as the list draws when the row wasn't drawn last frame or was drawn
//! somewhere else (scrolled, or moved by a row above changing): the part has moved out from
//! under the pointer, and nothing would ever say it was left.

use gpui::{Context, Pixels};

use super::VirtualList;

/// The row held, by the caller's key, at its loaded index, where its top was drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Held {
    pub key: u64,
    pub ix: usize,
    pub top: Pixels,
}

impl VirtualList {
    /// Row `position` (known to the caller as `key`) stays hovered while the pointer is on a
    /// part of it drawn outside its plate. Ignored for a row not drawn last frame.
    pub fn hold_hover(&mut self, key: u64, position: usize, cx: &mut Context<Self>) {
        let Some(ix) = self.loaded_ix(position) else {
            return;
        };
        let Some(drawn) = self.drawn.borrow().get(ix) else {
            return;
        };
        let held = Held {
            key,
            ix,
            top: drawn.bounds.top(),
        };
        if self.held != Some(held) {
            self.held = Some(held);
            cx.notify();
        }
    }

    /// The part of the row known as `key` was left: it is hovered no longer (another row's
    /// hold stays).
    pub fn release_hover(&mut self, key: u64, cx: &mut Context<Self>) {
        if self.held.is_some_and(|h| h.key == key) {
            self.held = None;
            cx.notify();
        }
    }

    /// The position of the row held hovered, if any.
    #[must_use]
    pub fn held_hover(&self) -> Option<usize> {
        self.held_position()
    }

    pub(super) fn held_position(&self) -> Option<usize> {
        self.held.map(|h| self.first + h.ix)
    }

    /// Drops the hold if its row wasn't drawn last frame, or was drawn somewhere else.
    pub(super) fn check_held(&mut self) {
        let Some(held) = self.held else {
            return;
        };
        let drawn = self.drawn.borrow().get(held.ix);
        if drawn.is_none_or(|d| d.bounds.top() != held.top) {
            self.held = None;
        }
    }
}
