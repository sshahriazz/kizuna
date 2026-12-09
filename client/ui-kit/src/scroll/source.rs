//! What a bar scrolls (ported from v1): a `ScrollHandle` pane or a GPUI `list`, read and moved
//! in px with `scrolled` counted down from the top.

use gpui::{ListState, Pixels, ScrollHandle, point};

/// A pane a bar can read and move.
pub(super) trait Source {
    /// The pane's height.
    fn viewport(&self) -> Pixels;
    /// How much further than its height the content reaches.
    fn max(&self) -> Pixels;
    /// How far down it is scrolled (≥ 0).
    fn scrolled(&self) -> Pixels;
    fn scroll_to(&self, y: Pixels);
    /// A thumb drag starts (`true`) or ends.
    fn dragging(&self, _: bool) {}
}

impl Source for ScrollHandle {
    fn viewport(&self) -> Pixels {
        self.bounds().size.height
    }
    fn max(&self) -> Pixels {
        self.max_offset().y
    }
    fn scrolled(&self) -> Pixels {
        -self.offset().y
    }
    fn scroll_to(&self, y: Pixels) {
        self.set_offset(point(self.offset().x, -y));
    }
}

impl Source for ListState {
    fn viewport(&self) -> Pixels {
        self.viewport_bounds().size.height
    }
    fn max(&self) -> Pixels {
        self.max_offset_for_scrollbar().y
    }
    fn scrolled(&self) -> Pixels {
        -self.scroll_px_offset_for_scrollbar().y
    }
    fn scroll_to(&self, y: Pixels) {
        self.set_offset_from_scrollbar(point(Pixels::ZERO, -y));
    }
    fn dragging(&self, started: bool) {
        // The list keeps its height steady while the thumb is held, though rows coming into
        // view get measured.
        if started {
            self.scrollbar_drag_started();
        } else {
            self.scrollbar_drag_ended();
        }
    }
}
