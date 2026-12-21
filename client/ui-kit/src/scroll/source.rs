//! What a bar scrolls (ported from v1): a `ScrollHandle` pane (down, or sideways) or a GPUI
//! `list`, read and moved in px along the bar's axis, with `scrolled` counted from the start
//! (the top, or the left edge). A view that keeps its own scroll (the data table's sideways
//! scroll) is a source too.

use gpui::{App, ListState, Pixels, ScrollHandle, point};

/// A pane a bar can read and move, along one axis.
pub(crate) trait Source {
    /// The pane's length along the axis.
    fn viewport(&self, cx: &App) -> Pixels;
    /// How much further than its length the content reaches.
    fn max(&self, cx: &App) -> Pixels;
    /// How far along it is scrolled (≥ 0).
    fn scrolled(&self, cx: &App) -> Pixels;
    fn scroll_to(&self, at: Pixels, cx: &mut App);
    /// A thumb drag starts (`true`) or ends.
    fn dragging(&self, _: bool) {}
}

impl Source for ScrollHandle {
    fn viewport(&self, _: &App) -> Pixels {
        self.bounds().size.height
    }
    fn max(&self, _: &App) -> Pixels {
        self.max_offset().y
    }
    fn scrolled(&self, _: &App) -> Pixels {
        -self.offset().y
    }
    fn scroll_to(&self, y: Pixels, _: &mut App) {
        self.set_offset(point(self.offset().x, -y));
    }
}

/// A `ScrollHandle` pane scrolled sideways (a wide table, the permission matrix).
pub(crate) struct Sideways(pub(crate) ScrollHandle);

impl Source for Sideways {
    fn viewport(&self, _: &App) -> Pixels {
        self.0.bounds().size.width
    }
    fn max(&self, _: &App) -> Pixels {
        self.0.max_offset().x
    }
    fn scrolled(&self, _: &App) -> Pixels {
        -self.0.offset().x
    }
    fn scroll_to(&self, x: Pixels, _: &mut App) {
        self.0.set_offset(point(-x, self.0.offset().y));
    }
}

impl Source for ListState {
    fn viewport(&self, _: &App) -> Pixels {
        self.viewport_bounds().size.height
    }
    fn max(&self, _: &App) -> Pixels {
        self.max_offset_for_scrollbar().y
    }
    fn scrolled(&self, _: &App) -> Pixels {
        -self.scroll_px_offset_for_scrollbar().y
    }
    fn scroll_to(&self, y: Pixels, _: &mut App) {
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
