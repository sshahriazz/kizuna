//! The ends of what is loaded, and what isn't measured yet: asking for older or newer pages as
//! the reader nears them, and giving rows not yet laid out a height estimate.

use gpui::Context;

use super::{LOAD_AHEAD, VirtualList, VirtualListEvent};

impl VirtualList {
    /// Asks for older history when the oldest rows come near.
    pub(super) fn check_older(&mut self, cx: &mut Context<Self>) {
        if self.first == 0 || self.waiting {
            return;
        }
        let oldest_shown = self
            .drawn
            .borrow()
            .ends()
            .map_or_else(|| self.state.logical_scroll_top().item_ix, |(old, _)| old);
        if oldest_shown < LOAD_AHEAD {
            self.waiting = true;
            cx.emit(VirtualListEvent::NeedOlder);
        }
    }

    /// Asks for newer rows when the newest loaded ones come near and newer ones aren't loaded.
    pub(super) fn check_newer(&mut self, cx: &mut Context<Self>) {
        if self.after == 0 || self.waiting_newer {
            return;
        }
        let len = self.state.item_count();
        let newest_shown = self.drawn.borrow().ends().map(|(_, new)| new);
        if newest_shown.is_none_or(|ix| ix + LOAD_AHEAD >= len) {
            self.waiting_newer = true;
            cx.emit(VirtualListEvent::NeedNewer);
        }
    }

    /// Whether rows not laid out yet need their estimate (new rows, or the width changed, which
    /// makes GPUI forget every height), and one can be made from the rows drawn.
    pub(super) fn needs_hints(&self) -> bool {
        let width_changed = self.hinted_width != Some(self.state.viewport_bounds().size.width);
        (self.unhinted || width_changed) && self.drawn.borrow().estimate().is_some()
    }

    /// Gives every row not laid out yet the mean height of the rows drawn, so the scrollbar
    /// counts them near right before they are measured; each is measured when it comes into
    /// view and its real height replaces the estimate. Nothing on screen moves: the list keeps
    /// its place by row, not by pixel.
    pub(super) fn hint(&mut self) {
        if !self.needs_hints() {
            return;
        }
        let Some(estimate) = self.drawn.borrow().estimate() else {
            return;
        };
        // GPUI's hint for every row without a height; a shared handle, so this is our state.
        drop(self.state.clone().with_uniform_item_height(estimate));
        self.unhinted = false;
        self.hinted_width = Some(self.state.viewport_bounds().size.width);
    }
}
