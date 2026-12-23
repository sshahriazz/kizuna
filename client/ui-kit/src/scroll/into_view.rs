//! Keeps the keyboard's row in sight (docs/04 §11.2): a list whose rows sit deep in its scroller
//! (under groups' headings, in a list inside a scroll area) scrolls just enough to show the row
//! the keyboard moved to. GPUI's `ScrollHandle::scroll_to_item` reaches only the scroller's own
//! children, and its `ScrollAnchor` always puts the row at the top.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Div, IntoElement, ParentElement as _, Pixels, Point, ScrollHandle, Styled as _, canvas, div,
    prelude::FluentBuilder as _,
};

use super::in_sight::moved;

/// Scrolls a [`ScrollHandle`]'s scroller to the row the keyboard is on. Keep it in the view that
/// draws the rows; [`IntoView::moved_to`] as the keyboard moves, and draw the current row through
/// [`IntoView::row`]. The wheel is never fought: only a move scrolls.
#[derive(Clone, Default)]
pub struct IntoView {
    scroll: ScrollHandle,
    asked: Rc<Cell<bool>>,
}

/// How far a scroller showing `top..bottom` moves (more negative: down) to show `row_top..
/// row_bottom` whole, by the least; a row taller than it shows its top.
pub(super) fn least(top: Pixels, bottom: Pixels, row_top: Pixels, row_bottom: Pixels) -> Pixels {
    if row_top < top || row_bottom - row_top > bottom - top {
        top - row_top
    } else if row_bottom > bottom {
        bottom - row_bottom
    } else {
        Pixels::ZERO
    }
}

impl IntoView {
    /// Scrolls what `track_scroll`s `scroll`.
    #[must_use]
    pub fn of(scroll: &ScrollHandle) -> Self {
        Self {
            scroll: scroll.clone(),
            asked: Rc::default(),
        }
    }

    /// The scroll it moves.
    #[must_use]
    pub const fn handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// The keyboard moved to row `index`: it is scrolled into sight as it is next drawn. The
    /// first row brings the top back, with what is over it (its group's heading).
    pub fn moved_to(&self, index: usize) {
        if index == 0 {
            self.asked.set(false);
            self.scroll.set_offset(Point::default());
        } else {
            self.asked.set(true);
        }
    }

    /// The keyboard reached something that isn't one of a list's rows (a file in the composer's
    /// tray): it is scrolled into sight as its [`IntoView::watch`] is next drawn.
    pub(crate) fn reached(&self) {
        self.asked.set(true);
    }

    /// `row` as drawn, watched while it is the `current` one.
    #[must_use]
    pub fn row(&self, current: bool, row: impl IntoElement) -> Div {
        let row = row.into_any_element();
        div()
            .relative()
            .w_full()
            .child(row)
            .when(current, |el| el.child(self.watch()))
    }

    /// Fills the current row and draws nothing: as it is placed, the scroller moves if asked.
    pub(crate) fn watch(&self) -> impl IntoElement + use<> {
        let this = self.clone();
        canvas(
            move |row, window, cx| {
                if !this.asked.take() {
                    return;
                }
                let view = this.scroll.bounds();
                let by = least(view.top(), view.bottom(), row.top(), row.bottom());
                if by != Pixels::ZERO {
                    let mut offset = this.scroll.offset();
                    offset.y += by;
                    this.scroll.set_offset(offset);
                    moved(cx);
                    // Placed already this frame: it shows moved in the next.
                    window.defer(cx, |window, _| window.refresh());
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn a_row_out_of_sight_moves_the_least() {
        let by = |top: f32, bottom: f32| least(px(100.), px(300.), px(top), px(bottom));
        assert_eq!(by(120., 150.), px(0.), "in sight: stays");
        assert_eq!(by(90., 120.), px(10.), "cut at the top: its top at the top");
        assert_eq!(
            by(290., 320.),
            px(-20.),
            "cut at the bottom: its bottom there"
        );
        assert_eq!(by(400., 700.), px(-300.), "taller than the pane: its top");
    }
}
