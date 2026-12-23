//! The keyboard's place (docs/04 §11.2): one Tab stop, ↑ ↓ between rows, Page Up / Page Down by
//! a screenful, Home / End to the ends. The active row is brought into view only when it isn't
//! (nothing moves for a row already on screen).

use gpui::{Context, ListOffset};

use super::VirtualList;
use super::drawn::wholly_inside;

impl VirtualList {
    /// Makes the row at `position` (in the whole set) active and brings it into view. Ignored if
    /// it isn't loaded.
    pub fn select(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(ix) = self.loaded_ix(position) {
            self.go(ix, cx);
        }
    }

    /// The newest row on screen (the last loaded one at the bottom).
    pub(super) fn newest_on_screen(&self) -> Option<usize> {
        let len = self.state.item_count();
        if len == 0 {
            return None;
        }
        self.on_screen()
            .last()
            .copied()
            .or(Some(if self.is_at_bottom() {
                len - 1
            } else {
                self.state.logical_scroll_top().item_ix.min(len - 1)
            }))
    }

    /// Moves the active row by `delta` (no active row yet: the newest on screen becomes active,
    /// without moving).
    pub(super) fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.state.item_count();
        if len == 0 {
            return;
        }
        let Some(from) = self.active else {
            let ix = self.newest_on_screen().unwrap_or(len - 1);
            self.go(ix, cx);
            return;
        };
        let to = from.saturating_add_signed(delta).min(len - 1);
        self.go(to, cx);
    }

    /// A screenful: the rows wholly on screen, less one kept for context.
    pub(super) fn page(&self) -> isize {
        let rows = self.on_screen().len().saturating_sub(1).max(1);
        isize::try_from(rows).unwrap_or(1)
    }

    pub(super) fn go(&mut self, ix: usize, cx: &mut Context<Self>) {
        let len = self.state.item_count();
        if len == 0 {
            return;
        }
        let ix = ix.min(len - 1);
        self.centring.set(0);
        self.active = Some(ix);
        self.reveal(ix, cx);
        cx.notify();
    }

    /// Scrolls just enough to show row `ix` whole; nothing moves if it already shows. The newest
    /// row goes back to the bottom, which follows new rows (gliding when near, §7.3 row 23).
    fn reveal(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix + 1 == self.state.item_count() {
            self.go_to_newest(cx);
            self.unseen = 0;
            return;
        }
        self.stop_glide();
        // The keys scroll the list too: a waiting hint waits for it to be still (`hints.rs`).
        self.hints.moved();
        let view = self.state.viewport_bounds();
        let drawn = self.drawn.borrow().get(ix);
        let first_drawn = self.drawn.borrow().ends().map(|(first, _)| first);
        let top = ListOffset {
            item_ix: ix,
            offset_in_item: gpui::Pixels::ZERO,
        };
        match drawn.map(|d| d.bounds) {
            Some(b) if wholly_inside(b, view) => {}
            Some(b) if b.top() < view.top() || b.size.height > view.size.height => {
                self.state.scroll_to(top);
            }
            Some(b) => self.state.scroll_by(b.bottom() - view.bottom()),
            // Off screen (a page jump): above goes to the top edge, below to the bottom edge.
            None if first_drawn.is_none_or(|first| ix < first) => self.state.scroll_to(top),
            None => self.state.scroll_to_reveal_item(ix),
        }
    }
}
