//! The data table's state and what it tells its owner (docs/04 §9.4): its columns and their
//! widths, how many rows it has, the keyboard's cell, the selected row, the sort, and how far
//! it is scrolled each way. The owner keeps the rows themselves and draws each cell on demand
//! ([`DataTable::new`]'s `render_cell`), so a table of 100,000 rows draws only the cells on
//! screen.

use std::cell::Cell as Shared;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, ListAlignment, ListState, Pixels,
    SharedString, Window, point, size,
};

use super::cell::Cell;
use super::column::{Column, SortDirection, Span, next_sort, spans};
use super::grid::GridCursor;
use crate::{ActiveTheme as _, Theme};

/// Draws the cell at a body row and a column (both counted from 0, in the order shown).
pub type RenderCell = Rc<dyn Fn(usize, usize, &mut Window, &mut App) -> Cell>;

/// What the table tells its owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TableEvent {
    /// A column's header was pressed (a click, Enter or Space): sort the rows so and call
    /// [`DataTable::refresh`]. The header already says so.
    Sorted {
        column: usize,
        direction: SortDirection,
    },
    /// A row was selected (a click, or Space on it).
    Selected(usize),
    /// Enter on a body cell (other than the row's actions).
    Activated { row: usize, column: usize },
    /// The row's actions were asked for: its `dots` button pressed, or Enter on it, or Shift+F10
    /// (the Menu key) anywhere on the row.
    Actions { row: usize },
    /// A column was resized (a drag ended, or ⌥← / ⌥→): keep the width if it should last.
    Resized { column: usize, width: Pixels },
}

/// A resize in progress: the column, and where the pointer and the width started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Drag {
    pub column: usize,
    pub pointer_x: Pixels,
    pub width: Pixels,
}

/// A data table (docs/04 §9.4 *Table*): a header row that stays on top, then the body's rows on
/// a GPUI list, both scrolling sideways together; one Tab stop with a grid cursor. Make it with
/// `cx.new` and [`DataTable::new`]; subscribe to [`TableEvent`].
pub struct DataTable {
    pub(super) label: SharedString,
    pub(super) columns: Rc<[Column]>,
    /// The widths people gave columns, by column; `None` keeps the column's own.
    pub(super) widths: Vec<Option<Pixels>>,
    pub(super) rows: usize,
    pub(super) render_cell: RenderCell,
    pub(super) list: ListState,
    pub(super) row_height: Pixels,
    pub(super) focus: FocusHandle,
    pub(super) had_focus: bool,
    pub(super) cursor: GridCursor,
    pub(super) selected: Option<usize>,
    pub(super) sort: Option<(usize, SortDirection)>,
    pub(super) scroll_x: Pixels,
    /// How far it can scroll sideways, as last laid out.
    pub(super) max_x: Pixels,
    /// Its width, measured as it is laid out (`None` before its first frame).
    pub(super) view: Rc<Shared<Option<Pixels>>>,
    pub(super) drag: Rc<Shared<Option<Drag>>>,
}

impl EventEmitter<TableEvent> for DataTable {}

impl Focusable for DataTable {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DataTable {
    /// A table named `label` ("Members"), with `columns` and `rows` body rows; `render_cell`
    /// draws the cell at a row and a column when it comes on screen.
    pub fn new(
        label: impl Into<SharedString>,
        columns: Vec<Column>,
        rows: usize,
        render_cell: impl Fn(usize, usize, &mut Window, &mut App) -> Cell + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = cx.theme();
        // GPUI takes the overdraw only here: a layout rule, the same in every identity.
        let (row_height, overdraw) = (theme.size.row_table, theme.layout.list_overdraw);
        let list =
            ListState::new(rows, ListAlignment::Top, overdraw).with_uniform_item_height(row_height);
        let widths = vec![None; columns.len()];
        Self {
            label: label.into(),
            columns: columns.into(),
            widths,
            rows,
            render_cell: Rc::new(render_cell),
            list,
            row_height,
            focus: cx.focus_handle().tab_stop(true),
            had_focus: false,
            cursor: GridCursor::default(),
            selected: None,
            sort: None,
            scroll_x: Pixels::ZERO,
            max_x: Pixels::ZERO,
            view: Rc::default(),
            drag: Rc::default(),
        }
    }

    #[must_use]
    pub const fn rows(&self) -> usize {
        self.rows
    }

    /// How tall the table is with every row showing: its header and its rows. A page whose
    /// table holds a few rows sizes it to this (up to a cap), so it never sits in a box with
    /// a large empty frame under its last row.
    #[must_use]
    pub fn content_height(&self, cx: &App) -> Pixels {
        let theme = cx.theme();
        let rows = f32::from(u16::try_from(self.rows).unwrap_or(u16::MAX));
        theme.size.row_line + theme.size.row_table * rows
    }

    #[must_use]
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// The table now has `rows` body rows (loaded, filtered): it goes back to its top. Rows that
    /// only changed in place (sorted, edited) need [`DataTable::refresh`] instead.
    pub fn set_rows(&mut self, rows: usize, cx: &mut Context<Self>) {
        self.rows = rows;
        self.list.reset_with_uniform_height(rows, self.row_height);
        self.cursor = self.cursor.clamped(rows, self.columns.len());
        self.selected = self.selected.filter(|&row| row < rows);
        cx.notify();
    }

    /// The rows changed in place (sorted, a cell edited): draw them again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// The sorted column and its direction.
    #[must_use]
    pub const fn sort(&self) -> Option<(usize, SortDirection)> {
        self.sort
    }

    /// Says the rows are sorted by `sort` (the owner's first order), without an event.
    pub fn set_sort(&mut self, sort: Option<(usize, SortDirection)>, cx: &mut Context<Self>) {
        self.sort = sort;
        cx.notify();
    }

    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Moves the keyboard's cell to body row `row` (clamped to the rows; its column kept),
    /// scrolled into view, and focuses the table: where focus goes when the row it was on
    /// leaves (a revoked invite: the next one).
    pub fn focus_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let column = self.cursor().column;
        self.go(
            GridCursor {
                row: row + 1,
                column,
            },
            cx,
        );
        window.focus(&self.focus, cx);
    }

    /// Selects body row `row` (or none), without an event.
    pub fn set_selected(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        self.selected = row.filter(|&row| row < self.rows);
        cx.notify();
    }

    /// The keyboard's cell.
    #[must_use]
    pub fn cursor(&self) -> GridCursor {
        self.cursor.clamped(self.rows, self.columns.len())
    }

    /// How far it is scrolled sideways.
    #[must_use]
    pub const fn scroll_x(&self) -> Pixels {
        self.scroll_x
    }

    /// The body rows any part of which is on screen.
    #[must_use]
    pub fn rows_on_screen(&self) -> Range<usize> {
        let view = self.list.viewport_bounds().size.height;
        let top = self.list.logical_scroll_top();
        let h = self.row_height;
        if h <= Pixels::ZERO || self.rows == 0 {
            return 0..0;
        }
        let first = top.item_ix.min(self.rows);
        let shown = ((top.offset_in_item + view) / h).ceil().max(0.);
        // A count of rows on one screen: small, whole and not negative.
        let end = first.saturating_add(shown as usize).min(self.rows);
        first..end
    }

    /// Where body row `row` is in the window, as last laid out (`None` while it is off
    /// screen, or before the first frame): a menu for the row opens against it.
    #[must_use]
    pub fn row_bounds(&self, row: usize) -> Option<Bounds<Pixels>> {
        if !self.rows_on_screen().contains(&row) {
            return None;
        }
        let body = self.list.viewport_bounds();
        let top = self.list.logical_scroll_top();
        let steps = f32::from(u16::try_from(row - top.item_ix).unwrap_or(u16::MAX));
        let y = body.origin.y - top.offset_in_item + self.row_height * steps;
        Some(Bounds::new(
            point(body.origin.x, y),
            size(body.size.width, self.row_height),
        ))
    }

    /// Column `column`'s width now, in this theme.
    #[must_use]
    pub fn column_width(&self, column: usize, cx: &App) -> Pixels {
        self.widths_in(cx.theme())
            .get(column)
            .copied()
            .unwrap_or_default()
    }

    /// Gives column `column` `width` (never under its minimum), without an event; `None` goes
    /// back to its own width.
    pub fn set_column_width(
        &mut self,
        column: usize,
        width: Option<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = self.columns.get(column) else {
            return;
        };
        let theme = cx.theme();
        let min = c.min(theme.text.small.size, theme.space.s1);
        if let Some(slot) = self.widths.get_mut(column) {
            *slot = width.map(|w| w.max(min));
        }
        cx.notify();
    }

    /// Each column's width in `theme`: the width people gave it, or its own in ems.
    pub(super) fn widths_in(&self, theme: &Theme) -> Vec<Pixels> {
        let (em, grid) = (theme.text.small.size, theme.space.s1);
        self.columns
            .iter()
            .zip(&self.widths)
            .map(|(c, w)| w.unwrap_or_else(|| c.base_width(em, grid)))
            .collect()
    }

    /// Where each column lies in a table `view` wide, in `theme`.
    pub(super) fn spans_in(&self, view: Option<Pixels>, theme: &Theme) -> (Vec<Span>, Pixels) {
        let widths = self.widths_in(theme);
        let total = widths.iter().fold(Pixels::ZERO, |a, &w| a + w);
        let view = view.unwrap_or(total);
        let grows = self.columns.iter().position(Column::grows);
        (spans(&widths, grows, view), view)
    }

    /// Moves the cursor to `cursor` (a click) and takes focus.
    pub(super) fn point_at(
        &mut self,
        cursor: GridCursor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cursor = cursor.clamped(self.rows, self.columns.len());
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// A column header pressed: sorts by it, ascending first, then each press turns it.
    pub(super) fn press_header(&mut self, column: usize, cx: &mut Context<Self>) {
        if !self.columns.get(column).is_some_and(Column::is_sortable) {
            return;
        }
        let direction = next_sort(self.sort, column);
        self.sort = Some((column, direction));
        cx.emit(TableEvent::Sorted { column, direction });
        cx.notify();
    }

    /// Body row `row` pressed, or Space on it.
    pub(super) fn select(&mut self, row: usize, cx: &mut Context<Self>) {
        if row >= self.rows {
            return;
        }
        self.selected = Some(row);
        cx.emit(TableEvent::Selected(row));
        cx.notify();
    }

    pub(super) fn ask_actions(&mut self, row: usize, cx: &mut Context<Self>) {
        if row < self.rows {
            cx.emit(TableEvent::Actions { row });
        }
    }

    /// A resize step or a drag's end: column `column` is `width` wide (never under its
    /// minimum); tells the owner.
    pub(super) fn resize(&mut self, column: usize, width: Pixels, cx: &mut Context<Self>) {
        if !self.columns.get(column).is_some_and(Column::is_resizable) {
            return;
        }
        self.set_column_width(column, Some(width), cx);
        let width = self.column_width(column, cx);
        cx.emit(TableEvent::Resized { column, width });
    }
}
