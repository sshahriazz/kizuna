//! A table's columns: their names, widths, alignment and sorting, and where each one lies
//! across the table. Pure: tested without a window.

use gpui::{Pixels, SharedString};

/// Which side of its cell a column's content sits on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// Text, people: at the start.
    #[default]
    Start,
    /// Numbers and dates: at the end, so their digits line up (docs/04 §9.4).
    End,
}

/// Which way a sorted column runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortDirection {
    Ascending,
    Descending,
}

impl SortDirection {
    /// What the column's header says after its name.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Ascending => "sorted ascending",
            Self::Descending => "sorted descending",
        }
    }

    #[must_use]
    pub const fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

/// The sort a press on `column`'s header asks for: ascending first, then each press turns it.
#[must_use]
pub fn next_sort(current: Option<(usize, SortDirection)>, column: usize) -> SortDirection {
    match current {
        Some((sorted, direction)) if sorted == column => direction.reversed(),
        _ => SortDirection::Ascending,
    }
}

/// One column: its name (the header's text and every cell's column name), its width in ems of
/// the cells' text, and what people can do with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    name: SharedString,
    /// In ems of the body text (`small`), so columns grow with the text size.
    width: f32,
    min_width: f32,
    align: Align,
    sortable: bool,
    resizable: bool,
    grow: bool,
}

/// The width a column has unless it says otherwise, in ems.
const DEFAULT_EMS: f32 = 10.;
/// The narrowest a column is resized to unless it says otherwise, in ems.
const MIN_EMS: f32 = 4.;

impl Column {
    /// A column named `name` ("Joined"), ten ems wide, resizable, not sortable.
    #[must_use]
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            width: DEFAULT_EMS,
            min_width: MIN_EMS,
            align: Align::Start,
            sortable: false,
            resizable: true,
            grow: false,
        }
    }

    /// `ems` wide (ems of the body text).
    #[must_use]
    pub const fn width(mut self, ems: f32) -> Self {
        self.width = ems;
        self
    }

    /// Never resized narrower than `ems`.
    #[must_use]
    pub const fn min_width(mut self, ems: f32) -> Self {
        self.min_width = ems;
        self
    }

    /// Numbers and dates: their content at the cell's end.
    #[must_use]
    pub const fn end(mut self) -> Self {
        self.align = Align::End;
        self
    }

    /// Its header sorts the table (the owner sorts the rows: [`super::TableEvent::Sorted`]).
    #[must_use]
    pub const fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// Its width can't be changed (the row actions' column).
    #[must_use]
    pub const fn fixed(mut self) -> Self {
        self.resizable = false;
        self
    }

    /// Takes the table's spare width (one column, usually the name).
    #[must_use]
    pub const fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    #[must_use]
    pub const fn name(&self) -> &SharedString {
        &self.name
    }

    #[must_use]
    pub const fn align(&self) -> Align {
        self.align
    }

    #[must_use]
    pub const fn is_sortable(&self) -> bool {
        self.sortable
    }

    #[must_use]
    pub const fn is_resizable(&self) -> bool {
        self.resizable
    }

    #[must_use]
    pub const fn grows(&self) -> bool {
        self.grow
    }

    /// Its width at rest for text `em` tall, on the `grid` (`space-1`).
    #[must_use]
    pub fn base_width(&self, em: Pixels, grid: Pixels) -> Pixels {
        snap(em * self.width, grid)
    }

    /// The narrowest it is resized to.
    #[must_use]
    pub fn min(&self, em: Pixels, grid: Pixels) -> Pixels {
        snap(em * self.min_width, grid)
    }
}

/// `width` rounded to the nearest whole step of `grid`.
fn snap(width: Pixels, grid: Pixels) -> Pixels {
    if grid <= Pixels::ZERO {
        return width;
    }
    grid * (width / grid).round()
}

/// Where a column lies: its left edge from the table's start and its width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub x: Pixels,
    pub width: Pixels,
}

impl Span {
    #[must_use]
    pub fn right(self) -> Pixels {
        self.x + self.width
    }
}

/// Each column's place, from `widths`; the first column that grows takes what `view` has
/// spare.
#[must_use]
pub fn spans(widths: &[Pixels], grows: Option<usize>, view: Pixels) -> Vec<Span> {
    let total: Pixels = widths.iter().copied().fold(Pixels::ZERO, |a, w| a + w);
    let spare = (view - total).max(Pixels::ZERO);
    let mut x = Pixels::ZERO;
    widths
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let width = if Some(i) == grows { w + spare } else { w };
            let span = Span { x, width };
            x += width;
            span
        })
        .collect()
}

/// The columns any part of which shows between `scroll` and `scroll + view`.
#[must_use]
pub fn shown(spans: &[Span], scroll: Pixels, view: Pixels) -> std::ops::Range<usize> {
    let first = spans
        .iter()
        .position(|s| s.right() > scroll)
        .unwrap_or(spans.len());
    let end = spans
        .iter()
        .rposition(|s| s.x < scroll + view)
        .map_or(first, |last| (last + 1).max(first));
    first..end
}

/// The scroll that shows `span` whole (as much of it as fits), moving as little as it can.
#[must_use]
pub fn reveal(span: Span, scroll: Pixels, view: Pixels) -> Pixels {
    if span.x < scroll || span.width >= view {
        span.x
    } else if span.right() > scroll + view {
        span.right() - view
    } else {
        scroll
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn columns_lie_side_by_side_and_one_takes_the_spare_width() {
        let widths = [px(100.), px(60.), px(40.)];
        let laid = spans(&widths, Some(0), px(300.));
        let first = Span {
            x: px(0.),
            width: px(200.),
        };
        assert_eq!(laid[0], first);
        assert_eq!(laid[2].x, px(260.));
        let tight = spans(&widths, Some(0), px(150.));
        assert_eq!(tight[0].width, px(100.), "no spare: nothing grows");
        assert_eq!(shown(&tight, px(0.), px(150.)), 0..2);
        assert_eq!(shown(&tight, px(110.), px(40.)), 1..2);
        assert_eq!(shown(&tight, px(170.), px(100.)), 2..3);
        assert_eq!(shown(&[], px(0.), px(100.)), 0..0);
    }

    #[test]
    fn revealing_a_column_moves_as_little_as_it_can() {
        let span = Span {
            x: px(200.),
            width: px(80.),
        };
        assert_eq!(reveal(span, px(0.), px(250.)), px(30.));
        assert_eq!(reveal(span, px(250.), px(100.)), px(200.));
        assert_eq!(reveal(span, px(190.), px(100.)), px(190.), "already whole");
        assert_eq!(
            reveal(span, px(0.), px(50.)),
            px(200.),
            "wider than the view"
        );
    }

    #[test]
    fn widths_are_ems_on_the_grid_and_sorting_turns() {
        let column = Column::new("Joined").width(7.3).sortable();
        assert_eq!(column.base_width(px(13.), px(4.)), px(96.));
        assert_eq!(column.min(px(13.), px(4.)), px(52.));
        assert_eq!(next_sort(None, 2), SortDirection::Ascending);
        let sorted = Some((2, SortDirection::Ascending));
        assert_eq!(next_sort(sorted, 2), SortDirection::Descending);
        assert_eq!(next_sort(sorted, 1), SortDirection::Ascending);
    }
}
