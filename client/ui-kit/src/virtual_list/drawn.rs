//! Where each row was drawn in the last frame, and what follows from it: the rows on screen,
//! the newest on screen, a screenful, and the height estimate for rows not yet measured. Plain
//! data, tested without a window.

use std::collections::BTreeMap;
use std::ops::Range;

use gpui::{Bounds, ListOffset, Pixels};

/// Layout rounding: a row this far past an edge still counts as inside it, in px.
const SLACK: f32 = 0.5;

/// One drawn row: its plate's bounds (window coordinates), the space above it that belongs to
/// no row (between groups of messages), and its opacity (below 1 while it fades).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Drawn {
    pub bounds: Bounds<Pixels>,
    pub gap: Pixels,
    pub opacity: f32,
}

/// The rows drawn in the last frame, by loaded index.
#[derive(Debug, Default)]
pub(super) struct Frame {
    rows: BTreeMap<usize, Drawn>,
}

/// Whether `inner` lies wholly inside `outer`'s top and bottom.
pub(super) fn wholly_inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    f32::from(inner.top()) >= f32::from(outer.top()) - SLACK
        && f32::from(inner.bottom()) <= f32::from(outer.bottom()) + SLACK
}

fn overlaps(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.bottom() > outer.top() && inner.top() < outer.bottom()
}

impl Frame {
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    pub fn record(&mut self, ix: usize, drawn: Drawn) {
        self.rows.insert(ix, drawn);
    }

    #[must_use]
    pub fn get(&self, ix: usize) -> Option<Drawn> {
        self.rows.get(&ix).copied()
    }

    #[must_use]
    pub fn contains(&self, ix: usize) -> bool {
        self.rows.contains_key(&ix)
    }

    /// The oldest and newest rows drawn.
    #[must_use]
    pub fn ends(&self) -> Option<(usize, usize)> {
        Some((*self.rows.keys().next()?, *self.rows.keys().next_back()?))
    }

    /// The loaded rows at `removed` were replaced by `added` rows: the rows drawn keep their
    /// place under their new indices; the replaced ones are forgotten.
    pub fn splice(&mut self, removed: Range<usize>, added: usize) {
        let rows = std::mem::take(&mut self.rows);
        self.rows = rows
            .into_iter()
            .filter_map(|(ix, drawn)| shift(ix, &removed, added).map(|ix| (ix, drawn)))
            .collect();
    }

    /// The rows wholly inside `view`, oldest first (or those partly inside, if a single row is
    /// taller than the view).
    #[must_use]
    pub fn on_screen(&self, view: Bounds<Pixels>) -> Vec<usize> {
        let whole: Vec<usize> = self
            .rows
            .iter()
            .filter(|(_, d)| wholly_inside(d.bounds, view))
            .map(|(ix, _)| *ix)
            .collect();
        if !whole.is_empty() {
            return whole;
        }
        self.rows
            .iter()
            .filter(|(_, d)| overlaps(d.bounds, view))
            .map(|(ix, _)| *ix)
            .collect()
    }

    /// Where the view's top edge falls, as GPUI's scroll anchor: the row under it (counting the
    /// space above the row as its own, as the list lays it out) and how far into that row.
    /// `None` if no drawn row reaches the view.
    #[must_use]
    pub fn top(&self, view: Bounds<Pixels>) -> Option<ListOffset> {
        let (ix, drawn) = self
            .rows
            .iter()
            .find(|(_, d)| d.bounds.bottom() > view.top())?;
        let row_top = drawn.bounds.top() - drawn.gap;
        Some(ListOffset {
            item_ix: *ix,
            offset_in_item: (view.top() - row_top).max(Pixels::ZERO),
        })
    }

    /// The height a row not yet measured is counted at: the mean of the rows drawn (each with
    /// the space above it). `None` until a row has been drawn.
    #[must_use]
    pub fn estimate(&self) -> Option<Pixels> {
        let count = self.rows.len();
        if count == 0 {
            return None;
        }
        let total: Pixels = self
            .rows
            .values()
            .map(|d| d.bounds.size.height + d.gap)
            .sum();
        Some(total / count as f32)
    }
}

/// Where loaded index `ix` goes when the rows at `removed` are replaced by `added` rows:
/// before them it stays, after them it moves by the difference, inside them it is gone.
#[must_use]
pub(super) fn shift(ix: usize, removed: &Range<usize>, added: usize) -> Option<usize> {
    if ix < removed.start {
        Some(ix)
    } else if ix >= removed.end {
        Some(ix + added - removed.len())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn row(top: f32, height: f32, gap: f32) -> Drawn {
        Drawn {
            bounds: Bounds::new(point(px(0.), px(top)), size(px(100.), px(height))),
            gap: px(gap),
            opacity: 1.0,
        }
    }

    fn view(top: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(top)), size(px(100.), px(height)))
    }

    #[test]
    fn rows_on_screen_are_the_whole_ones_or_else_the_one_that_fills_it() {
        let mut frame = Frame::default();
        frame.record(4, row(-10., 20., 0.)); // cut off at the top
        frame.record(5, row(10., 20., 0.));
        frame.record(6, row(30., 20., 0.));
        frame.record(7, row(90., 20., 0.)); // cut off at the bottom
        assert_eq!(frame.on_screen(view(0., 100.)), [5, 6]);
        assert_eq!(frame.on_screen(view(0., 50.4)), [5, 6], "rounding slack");
        let mut tall = Frame::default();
        tall.record(9, row(-50., 300., 0.));
        assert_eq!(tall.on_screen(view(0., 100.)), [9], "taller than the view");
        assert_eq!(frame.ends(), Some((4, 7)));
    }

    #[test]
    fn a_splice_keeps_rows_before_moves_rows_after_and_forgets_the_replaced() {
        assert_eq!(shift(2, &(3..5), 1), Some(2));
        assert_eq!(shift(3, &(3..5), 1), None);
        assert_eq!(shift(6, &(3..5), 1), Some(5));
        assert_eq!(shift(6, &(0..0), 10), Some(16), "a prepend");
        let mut frame = Frame::default();
        frame.record(1, row(0., 10., 0.));
        frame.record(4, row(10., 10., 0.));
        frame.record(8, row(20., 10., 0.));
        frame.splice(4..5, 3);
        assert_eq!(frame.ends(), Some((1, 10)));
        assert!(!frame.contains(4) && frame.contains(10));
    }

    #[test]
    fn the_top_is_the_row_under_the_views_top_edge() {
        let mut frame = Frame::default();
        assert_eq!(frame.top(view(0., 100.)), None);
        frame.record(3, row(-30., 20., 0.)); // above the view
        frame.record(4, row(-4., 20., 8.)); // under its top edge, with space above it
        frame.record(5, row(16., 20., 0.));
        let top = frame.top(view(0., 100.)).unwrap();
        assert_eq!((top.item_ix, top.offset_in_item), (4, px(12.)));
        let in_gap = frame.top(view(-8., 100.)).unwrap();
        assert_eq!(
            (in_gap.item_ix, in_gap.offset_in_item),
            (4, px(4.)),
            "in its space"
        );
    }

    #[test]
    fn unmeasured_rows_count_at_the_mean_drawn_height() {
        let mut frame = Frame::default();
        assert_eq!(frame.estimate(), None, "nothing drawn yet");
        frame.record(0, row(0., 20., 0.));
        frame.record(1, row(20., 40., 12.));
        assert_eq!(frame.estimate(), Some(px(36.)));
        frame.clear();
        assert_eq!(frame.estimate(), None);
    }
}
