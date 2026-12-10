//! The picker's grid as data (docs/04 §8.8.4): its sections in order, each under its heading,
//! laid out in rows of nine, and where the keyboard goes from a cell. No GPUI, so the keyboard
//! map is tested without a window.
//!
//! Cells are numbered in reading order across every section (0 is the first cell of the first
//! section); the list the grid scrolls is its lines, a heading line before each section's rows.

use crate::emoji::catalog::{Catalog, Group, Ref, SkinTone};

/// Cells a row.
pub const COLUMNS: usize = 9;

/// What a section holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Frequently used, first.
    Frequent,
    /// One group of the picker data.
    Group(Group),
    /// A search's results, alone.
    Results,
}

impl Kind {
    /// Its heading, and its tab's name.
    #[must_use]
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Frequent => "Frequently used",
            Self::Group(group) => group.heading(),
            Self::Results => "Results",
        }
    }

    /// Its category tab (0 is Frequently used), or `None` for results.
    #[must_use]
    pub fn tab(self) -> Option<usize> {
        match self {
            Self::Frequent => Some(0),
            Self::Group(group) => Group::ALL.iter().position(|g| *g == group).map(|i| i + 1),
            Self::Results => None,
        }
    }
}

/// One cell: the emoji drawn (in your skin tone) and the entry it stands for, whose variants
/// a right-click lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub shown: Ref,
    pub base: Ref,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: Kind,
    pub cells: Vec<Cell>,
}

/// One line of the list the grid scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// Section `section`'s heading.
    Heading(usize),
    /// A row of section `section`: `len` cells from cell `first`.
    Row {
        section: usize,
        first: usize,
        len: usize,
    },
}

/// Where the keyboard goes (§8.8.4's keyboard table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    /// Home and End: the row's ends.
    RowStart,
    RowEnd,
    /// ⌘↑ and ⌘↓ (Ctrl+Home, Ctrl+End): the first and last emoji.
    First,
    Last,
    /// Page Up and Page Down: by this many rows (the rows in view).
    PageUp(usize),
    PageDown(usize),
}

/// The grid: sections, their lines, and each row's place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grid {
    sections: Vec<Section>,
    /// Each section's first cell.
    starts: Vec<usize>,
    lines: Vec<Line>,
    /// Each section's heading line.
    headings: Vec<usize>,
    /// Each row: its line, first cell and length.
    rows: Vec<(usize, usize, usize)>,
    cells: usize,
}

impl Grid {
    /// The grid of `sections`; a section with no cells is left out.
    #[must_use]
    pub fn new(sections: Vec<Section>) -> Self {
        let sections: Vec<Section> = sections
            .into_iter()
            .filter(|s| !s.cells.is_empty())
            .collect();
        let mut grid = Self::default();
        for (index, section) in sections.iter().enumerate() {
            grid.starts.push(grid.cells);
            grid.headings.push(grid.lines.len());
            grid.lines.push(Line::Heading(index));
            for chunk in section.cells.chunks(COLUMNS) {
                grid.rows.push((grid.lines.len(), grid.cells, chunk.len()));
                grid.lines.push(Line::Row {
                    section: index,
                    first: grid.cells,
                    len: chunk.len(),
                });
                grid.cells += chunk.len();
            }
        }
        grid.sections = sections;
        grid
    }

    /// The picker's grid with nothing searched: Frequently used (`frequent`, as kept) and
    /// every group, every entry that takes a skin tone in `tone`.
    #[must_use]
    pub fn browse(catalog: &Catalog, frequent: &[&str], tone: SkinTone) -> Self {
        let toned = |r: Ref| Cell {
            shown: match r {
                Ref::Base(_) => catalog.toned(r, tone),
                Ref::Variant(_) => r,
            },
            base: r,
        };
        let mut sections = vec![Section {
            kind: Kind::Frequent,
            cells: frequent
                .iter()
                .filter_map(|text| catalog.find(text))
                .map(toned)
                .collect(),
        }];
        sections.extend(Group::ALL.into_iter().map(|group| {
            Section {
                kind: Kind::Group(group),
                cells: catalog
                    .group(group)
                    .map(|(i, _)| toned(Ref::Base(i)))
                    .collect(),
            }
        }));
        Self::new(sections)
    }

    /// A search's results (base entries, ranked) under one heading, in `tone`.
    #[must_use]
    pub fn results(catalog: &Catalog, found: &[u32], tone: SkinTone) -> Self {
        let cells = found
            .iter()
            .map(|&i| Cell {
                shown: catalog.toned(Ref::Base(i), tone),
                base: Ref::Base(i),
            })
            .collect();
        Self::new(vec![Section {
            kind: Kind::Results,
            cells,
        }])
    }

    #[must_use]
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    #[must_use]
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// How many cells.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.cells
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.cells == 0
    }

    /// Cell `n`: its section, its place in the section, and what it shows.
    #[must_use]
    pub fn cell(&self, n: usize) -> Option<(usize, usize, Cell)> {
        if n >= self.cells {
            return None;
        }
        let section = self.starts.partition_point(|&s| s <= n).checked_sub(1)?;
        let at = n - self.starts[section];
        let cell = *self.sections.get(section)?.cells.get(at)?;
        Some((section, at, cell))
    }

    /// Section `section`'s heading line.
    #[must_use]
    pub fn heading_line(&self, section: usize) -> Option<usize> {
        self.headings.get(section).copied()
    }

    /// Section `section`'s first cell.
    #[must_use]
    pub fn first_cell(&self, section: usize) -> Option<usize> {
        self.starts.get(section).copied()
    }

    /// The section a line belongs to.
    #[must_use]
    pub fn section_of_line(&self, line: usize) -> Option<usize> {
        match self.lines.get(line)? {
            Line::Heading(section) | Line::Row { section, .. } => Some(*section),
        }
    }

    /// The section that is category tab `tab` (0 is Frequently used).
    #[must_use]
    pub fn section_of_tab(&self, tab: usize) -> Option<usize> {
        self.sections.iter().position(|s| s.kind.tab() == Some(tab))
    }

    /// The row holding cell `n`.
    fn row_of(&self, n: usize) -> usize {
        self.rows
            .partition_point(|&(_, first, _)| first <= n)
            .saturating_sub(1)
    }

    /// The line holding cell `n`.
    #[must_use]
    pub fn line_of(&self, n: usize) -> usize {
        self.rows
            .get(self.row_of(n))
            .map_or(0, |&(line, _, _)| line)
    }

    /// The cell the keyboard reaches from `n` with `step`.
    #[must_use]
    pub fn step(&self, n: usize, step: Move) -> usize {
        if self.cells == 0 {
            return 0;
        }
        let n = n.min(self.cells - 1);
        let row = self.row_of(n);
        let (_, first, len) = self.rows[row];
        let column = n - first;
        let to_row = |target: usize| {
            let (_, first, len) = self.rows[target];
            first + column.min(len - 1)
        };
        let last_row = self.rows.len() - 1;
        match step {
            Move::Left => n.saturating_sub(1),
            Move::Right => (n + 1).min(self.cells - 1),
            Move::Up => to_row(row.saturating_sub(1)),
            Move::Down => to_row((row + 1).min(last_row)),
            Move::RowStart => first,
            Move::RowEnd => first + len - 1,
            Move::First => 0,
            Move::Last => self.cells - 1,
            Move::PageUp(rows) => to_row(row.saturating_sub(rows.max(1))),
            Move::PageDown(rows) => to_row((row + rows.max(1)).min(last_row)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emoji::catalog::catalog;

    /// Sections of 3, 11 and 9 cells.
    fn small() -> Grid {
        let cells = |n: u32| {
            (0..n).map(|i| Cell {
                shown: Ref::Base(i),
                base: Ref::Base(i),
            })
        };
        Grid::new(vec![
            Section {
                kind: Kind::Frequent,
                cells: cells(3).collect(),
            },
            Section {
                kind: Kind::Results,
                cells: Vec::new(),
            },
            Section {
                kind: Kind::Group(Group::Smileys),
                cells: cells(11).collect(),
            },
            Section {
                kind: Kind::Group(Group::People),
                cells: cells(9).collect(),
            },
        ])
    }

    #[test]
    fn sections_are_laid_out_in_rows_of_nine_under_headings() {
        let grid = small();
        assert_eq!(grid.sections().len(), 3, "an empty section is left out");
        assert_eq!(grid.len(), 23);
        assert_eq!(
            grid.lines(),
            &[
                Line::Heading(0),
                Line::Row {
                    section: 0,
                    first: 0,
                    len: 3
                },
                Line::Heading(1),
                Line::Row {
                    section: 1,
                    first: 3,
                    len: 9
                },
                Line::Row {
                    section: 1,
                    first: 12,
                    len: 2
                },
                Line::Heading(2),
                Line::Row {
                    section: 2,
                    first: 14,
                    len: 9
                },
            ]
        );
        assert_eq!(grid.cell(13).map(|(s, at, _)| (s, at)), Some((1, 10)));
        assert_eq!(grid.line_of(13), 4);
        assert_eq!(grid.heading_line(2), Some(5));
        assert_eq!(grid.section_of_tab(2), Some(2), "People is tab 2");
        assert_eq!(grid.section_of_line(4), Some(1));
    }

    #[test]
    fn the_arrows_move_in_reading_order_across_rows_and_headings() {
        let grid = small();
        assert_eq!(grid.step(2, Move::Right), 3, "into the next section");
        assert_eq!(grid.step(3, Move::Left), 2);
        assert_eq!(grid.step(0, Move::Left), 0);
        assert_eq!(grid.step(22, Move::Right), 22);
        assert_eq!(grid.step(1, Move::Down), 4, "same column in the next row");
        assert_eq!(grid.step(8, Move::Down), 13, "a short row: its last cell");
        assert_eq!(grid.step(13, Move::Down), 15);
        assert_eq!(grid.step(4, Move::Up), 1);
        assert_eq!(
            grid.step(10, Move::Up),
            2,
            "a short row above: its last cell"
        );
        assert_eq!(grid.step(1, Move::Up), 1, "the first row stays");
    }

    #[test]
    fn home_end_pages_and_the_ends() {
        let grid = small();
        assert_eq!(grid.step(7, Move::RowStart), 3);
        assert_eq!(grid.step(7, Move::RowEnd), 11);
        assert_eq!(grid.step(13, Move::RowEnd), 13);
        assert_eq!(grid.step(9, Move::First), 0);
        assert_eq!(grid.step(9, Move::Last), 22);
        assert_eq!(
            grid.step(1, Move::PageDown(2)),
            13,
            "two rows down, clamped to its length"
        );
        assert_eq!(grid.step(1, Move::PageDown(9)), 15, "the last row");
        assert_eq!(grid.step(16, Move::PageUp(2)), 5);
        assert_eq!(grid.step(16, Move::PageUp(9)), 2);
    }

    #[test]
    fn browsing_shows_every_group_in_your_tone() {
        let c = catalog();
        let grid = Grid::browse(c, &["👍", "not an emoji"], SkinTone::Medium);
        assert_eq!(grid.sections().len(), 10);
        assert_eq!(
            grid.sections()[0].cells.len(),
            1,
            "unknown entries are left out"
        );
        let thumbs = grid.sections()[0].cells[0];
        let shown = c.get(thumbs.shown).map(|e| e.name.to_string());
        assert_eq!(shown.as_deref(), Some("thumbs up: medium skin tone"));
        assert_eq!(grid.len(), 1 + 1_749);
        let results = Grid::results(c, &[0, 1], SkinTone::Default);
        assert_eq!(results.sections()[0].kind, Kind::Results);
        assert_eq!(results.len(), 2);
    }
}
