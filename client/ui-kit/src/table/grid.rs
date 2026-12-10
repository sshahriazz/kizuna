//! The keyboard's place in a table (docs/04 §9.4, §11.2): a cursor over the header row and the
//! body's rows, the moves the grid keys make, and how far the body scrolls to show a row. Pure:
//! tested without a window.

use gpui::Pixels;

/// The grid's cursor: a row (0 is the header row; body row `r` is row `r + 1`, as screen
/// readers count them) and a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GridCursor {
    pub row: usize,
    pub column: usize,
}

impl Default for GridCursor {
    /// The first body row's first cell.
    fn default() -> Self {
        Self { row: 1, column: 0 }
    }
}

/// A move of the cursor, from a grid key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    /// Home: the row's first cell.
    RowStart,
    /// End: the row's last cell.
    RowEnd,
    /// Ctrl+Home (⌘↑): the first body row's first cell, the body scrolled to its top. The
    /// header stays on screen, one ↑ away.
    First,
    /// Ctrl+End (⌘↓): the last row's last cell.
    Last,
    /// Page Up by this many rows, stopping at the first body row.
    PageUp(usize),
    /// Page Down by this many rows, stopping at the last.
    PageDown(usize),
}

impl GridCursor {
    /// The body row it is on (`None` in the header).
    #[must_use]
    pub const fn body_row(self) -> Option<usize> {
        self.row.checked_sub(1)
    }

    /// Kept inside a table of `rows` body rows and `columns` columns (rows were removed).
    #[must_use]
    pub fn clamped(self, rows: usize, columns: usize) -> Self {
        Self {
            row: self.row.min(rows),
            column: self.column.min(columns.saturating_sub(1)),
        }
    }

    /// Where `step` takes the cursor in a table of `rows` body rows and `columns` columns.
    #[must_use]
    pub fn moved(self, step: Move, rows: usize, columns: usize) -> Self {
        if columns == 0 {
            return self;
        }
        let (last_row, last_column) = (rows, columns - 1);
        let Self { row, column } = self.clamped(rows, columns);
        let (row, column) = match step {
            Move::Left => (row, column.saturating_sub(1)),
            Move::Right => (row, (column + 1).min(last_column)),
            Move::Up => (row.saturating_sub(1), column),
            Move::Down => ((row + 1).min(last_row), column),
            Move::RowStart => (row, 0),
            Move::RowEnd => (row, last_column),
            Move::First => (last_row.min(1), 0),
            Move::Last => (last_row, last_column),
            Move::PageUp(_) if row == 0 => (0, column),
            Move::PageUp(by) => (row.saturating_sub(by.max(1)).max(1), column),
            Move::PageDown(by) => (row.saturating_add(by.max(1)).min(last_row), column),
        };
        Self { row, column }
    }
}

/// The body's scroll (from its first row's top) that shows body row `row` whole, rows `height`
/// tall in a body `view` tall, scrolled to `top` now; moving as little as it can. `None`: it
/// already shows whole.
#[must_use]
pub fn reveal_row(row: usize, top: Pixels, view: Pixels, height: Pixels) -> Option<Pixels> {
    let start = height * row as f32;
    let end = start + height;
    if start < top || (height >= view && start != top) {
        Some(start)
    } else if end > top + view {
        Some(end - view)
    } else {
        None
    }
}

/// How many rows a Page key moves: the rows wholly in view, less one kept for context.
#[must_use]
pub fn page(view: Pixels, height: Pixels) -> usize {
    if height <= Pixels::ZERO {
        return 1;
    }
    let whole = (view / height).floor().max(0.) as usize;
    whole.saturating_sub(1).max(1)
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    const ROWS: usize = 100;
    const COLUMNS: usize = 5;

    fn at(row: usize, column: usize) -> GridCursor {
        GridCursor { row, column }
    }

    #[test]
    fn arrows_stop_at_the_edges_and_up_reaches_the_header() {
        let moved = |from: GridCursor, step| from.moved(step, ROWS, COLUMNS);
        assert_eq!(moved(at(1, 0), Move::Left), at(1, 0));
        assert_eq!(moved(at(1, 4), Move::Right), at(1, 4));
        assert_eq!(moved(at(1, 2), Move::Up), at(0, 2), "the header row");
        assert_eq!(moved(at(0, 2), Move::Up), at(0, 2));
        assert_eq!(moved(at(100, 2), Move::Down), at(100, 2));
        assert_eq!(moved(at(7, 2), Move::RowStart), at(7, 0));
        assert_eq!(moved(at(7, 2), Move::RowEnd), at(7, 4));
    }

    #[test]
    fn ctrl_home_and_end_and_the_page_keys() {
        let moved = |from: GridCursor, step| from.moved(step, ROWS, COLUMNS);
        assert_eq!(moved(at(50, 3), Move::First), at(1, 0));
        assert_eq!(moved(at(0, 3), Move::Last), at(100, 4));
        assert_eq!(moved(at(50, 3), Move::PageUp(10)), at(40, 3));
        assert_eq!(
            moved(at(5, 3), Move::PageUp(10)),
            at(1, 3),
            "stops at the body's top"
        );
        assert_eq!(moved(at(0, 3), Move::PageUp(10)), at(0, 3));
        assert_eq!(moved(at(0, 3), Move::PageDown(10)), at(10, 3));
        assert_eq!(moved(at(95, 3), Move::PageDown(10)), at(100, 3));
        assert_eq!(
            at(1, 0).moved(Move::First, 0, COLUMNS),
            at(0, 0),
            "no rows: the header"
        );
        assert_eq!(at(9, 9).clamped(3, 2), at(3, 1));
    }

    #[test]
    fn revealing_a_row_scrolls_as_little_as_it_can() {
        let (h, view) = (px(36.), px(360.));
        assert_eq!(reveal_row(3, px(0.), view, h), None, "already whole");
        assert_eq!(reveal_row(10, px(0.), view, h), Some(px(36.)), "just below");
        assert_eq!(reveal_row(2, px(100.), view, h), Some(px(72.)), "above");
        assert_eq!(
            reveal_row(2, px(80.), view, h),
            Some(px(72.)),
            "cut at the top"
        );
        assert_eq!(
            reveal_row(500, px(0.), view, h),
            Some(px(17_676.)),
            "far below"
        );
        assert_eq!(page(view, h), 9);
        assert_eq!(page(px(20.), h), 1);
    }
}
