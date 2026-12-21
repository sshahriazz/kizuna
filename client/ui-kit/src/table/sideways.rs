//! The data table's sideways bar (docs/04 §5.1: a wide table scrolls sideways inside its own
//! container; §9.5 Scrollbar): the table keeps its own sideways scroll (only the columns on
//! screen are drawn), so the bar reads and moves it through the table itself. It shows only
//! while the columns are wider than the table.

use gpui::{App, Pixels, WeakEntity};

use super::state::DataTable;
use crate::scroll::Source;

/// The table's sideways scroll, as the bar sees it.
pub(super) struct Across(pub(super) WeakEntity<DataTable>);

impl Across {
    fn read<T: Default>(&self, cx: &App, f: impl FnOnce(&DataTable) -> T) -> T {
        self.0.upgrade().map(|t| f(t.read(cx))).unwrap_or_default()
    }
}

impl Source for Across {
    fn viewport(&self, cx: &App) -> Pixels {
        self.read(cx, |t| t.view.get().unwrap_or_default())
    }
    fn max(&self, cx: &App) -> Pixels {
        self.read(cx, |t| t.max_x)
    }
    fn scrolled(&self, cx: &App) -> Pixels {
        self.read(cx, |t| t.scroll_x)
    }
    fn scroll_to(&self, x: Pixels, cx: &mut App) {
        let Some(table) = self.0.upgrade() else {
            return;
        };
        table.update(cx, |t, cx| {
            let x = x.clamp(Pixels::ZERO, t.max_x.max(Pixels::ZERO));
            if x != t.scroll_x {
                t.scroll_x = x;
                cx.notify();
            }
        });
    }
}
