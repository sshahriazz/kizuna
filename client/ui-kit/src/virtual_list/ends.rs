//! The ends of what is loaded: asking for older or newer pages as the reader nears them.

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
}
