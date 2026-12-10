//! The table's keys and wheel (docs/04 §9.4, §11.2): ← → ↑ ↓ move the cursor a cell, Home and
//! End to the row's ends, Ctrl+Home and Ctrl+End (⌘↑ and ⌘↓) to the first and last cells,
//! Page Up and Page Down by a screenful less one row. Enter or Space on a header sorts by it;
//! Space on a body row selects it; Enter activates the cell (or asks for the row's actions on
//! its actions cell); Shift+F10 asks for the row's actions anywhere on it. ⌥← and ⌥→ narrow
//! and widen the cursor's column. The cursor's cell is brought into view only when it isn't
//! (nothing moves for a cell already whole on screen). The wheel's sideways part scrolls the
//! header and the body together; its up-and-down part is the list's.

use std::rc::Rc;

use gpui::{Context, KeyDownEvent, ListOffset, Pixels, ScrollEvent, Window};

use super::column::reveal;
use super::grid::{self, GridCursor, Move, reveal_row};
use super::state::{DataTable, TableEvent};
use crate::ActiveTheme as _;

impl DataTable {
    pub(super) fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        let jump = m.control || m.platform;
        let step = match key {
            "left" | "right" if m.alt => {
                self.nudge_width(key == "right", cx);
                cx.stop_propagation();
                return;
            }
            "enter" | "space" if !(jump || m.alt) => {
                self.press_cursor(key == "space", window, cx);
                cx.stop_propagation();
                return;
            }
            "up" if m.platform => Move::First,
            "down" if m.platform => Move::Last,
            "home" if jump => Move::First,
            "end" if jump => Move::Last,
            "left" => Move::Left,
            "right" => Move::Right,
            "up" => Move::Up,
            "down" => Move::Down,
            "home" => Move::RowStart,
            "end" => Move::RowEnd,
            "pageup" => Move::PageUp(self.page()),
            "pagedown" => Move::PageDown(self.page()),
            _ => return,
        };
        let to = self.cursor().moved(step, self.rows, self.columns.len());
        self.go(to, cx);
        cx.stop_propagation();
    }

    /// Moves the cursor to `to` and brings its cell into view.
    pub(super) fn go(&mut self, to: GridCursor, cx: &mut Context<Self>) {
        self.cursor = to.clamped(self.rows, self.columns.len());
        if let Some(row) = self.cursor.body_row() {
            self.show_row(row);
        }
        self.show_column(self.cursor.column, cx);
        cx.notify();
    }

    /// Shift+F10 or the Menu key: the cursor's row's actions.
    pub(super) fn cursor_actions(&mut self, cx: &mut Context<Self>) {
        match self.cursor().body_row() {
            Some(row) => self.ask_actions(row, cx),
            None => cx.propagate(),
        }
    }

    /// The wheel's sideways part.
    pub(super) fn on_wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dx = event.delta.pixel_delta(window.line_height()).x;
        if dx == Pixels::ZERO {
            return;
        }
        let to = (self.scroll_x - dx).clamp(Pixels::ZERO, self.max_x.max(Pixels::ZERO));
        if to != self.scroll_x {
            self.scroll_x = to;
            cx.notify();
        }
    }

    /// Arriving (Tab, a click): a cursor scrolled away from comes to the first row on screen,
    /// so the keyboard starts where the reader is looking.
    pub(super) fn arrive(&mut self, focused: bool) {
        if focused && !self.had_focus {
            let shown = self.rows_on_screen();
            if let Some(row) = self.cursor().body_row()
                && !shown.is_empty()
                && !shown.contains(&row)
            {
                self.cursor.row = shown.start + 1;
            }
        }
        self.had_focus = focused;
    }

    /// Enter (`space` false) or Space on the cursor's cell.
    fn press_cursor(&mut self, space: bool, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor();
        let Some(row) = cursor.body_row() else {
            self.press_header(cursor.column, cx);
            return;
        };
        if space {
            self.select(row, cx);
            return;
        }
        let render = Rc::clone(&self.render_cell);
        if render(row, cursor.column, window, cx).is_actions() {
            self.ask_actions(row, cx);
        } else {
            cx.emit(TableEvent::Activated {
                row,
                column: cursor.column,
            });
        }
    }

    /// ⌥← and ⌥→: the cursor's column narrower or wider by `splitter_key_step`.
    fn nudge_width(&mut self, wider: bool, cx: &mut Context<Self>) {
        let column = self.cursor().column;
        let step = cx.theme().layout.splitter_key_step;
        let now = self.column_width(column, cx);
        self.resize(column, if wider { now + step } else { now - step }, cx);
        self.show_column(column, cx);
    }

    /// A screenful for the Page keys.
    fn page(&self) -> usize {
        grid::page(self.list.viewport_bounds().size.height, self.row_height)
    }

    /// Scrolls the body just enough to show body row `row` whole.
    fn show_row(&self, row: usize) {
        let h = self.row_height;
        let view = self.list.viewport_bounds().size.height;
        let top = self.list.logical_scroll_top();
        let now = h * top.item_ix as f32 + top.offset_in_item;
        if let Some(y) = reveal_row(row, now, view, h) {
            // Whole rows above `y`: a row index, not negative.
            let item_ix = (y / h).floor().max(0.) as usize;
            self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: y - h * item_ix as f32,
            });
        }
    }

    /// Scrolls sideways just enough to show column `column` whole (as much as fits).
    fn show_column(&mut self, column: usize, cx: &gpui::App) {
        let (laid, view) = self.spans_in(self.view.get(), cx.theme());
        if let Some(&span) = laid.get(column) {
            self.scroll_x = reveal(span, self.scroll_x, view);
        }
    }
}
