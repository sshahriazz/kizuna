//! The body's rows and cells (docs/04 §9.4 *Table*): each row `size-row-table` tall with a
//! `line-divider` rule in `border-subtle` under it, a press-core row (`bg-hover` under the
//! pointer, `bg-pressed` pressed, `bg-selected` selected, as a line row's layers); each cell
//! padded `space-3`, laid at its column's place less the sideways scroll, only the columns on
//! screen. A cell is a grid cell named by its words with its column's index; the cursor's cell
//! is the grid's active descendant while the grid has focus, with `ring-focus` inside it while
//! focus came from the keyboard.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window, div, prelude::FluentBuilder as _,
};

use super::column::{Align, Column, Span};
use super::grid::GridCursor;
use super::state::{DataTable, RenderCell};
use crate::list_item::{RowKind, RowState, row_layers};
use crate::press::Press;
use crate::traits::{Clickable as _, Selectable as _};
use crate::typography::TypeStyle;
use crate::{ActiveTheme as _, Theme};

/// What the header and every row of this frame share.
#[derive(Clone)]
pub(super) struct Frame {
    pub spans: Rc<[Span]>,
    /// The columns on screen.
    pub shown: Range<usize>,
    pub scroll_x: Pixels,
    pub cursor: GridCursor,
    pub focused: bool,
    /// Focus came from the keyboard: the cursor's cell shows the ring.
    pub ringed: bool,
}

impl Frame {
    /// Whether the cell at `row` (0 is the header) and `column` is the cursor's, and so the
    /// grid's active descendant while it has focus, ringed while focus came from the keyboard.
    pub fn cursor_at(&self, row: usize, column: usize) -> (bool, bool) {
        let here = self.cursor == GridCursor { row, column };
        (here && self.focused, here && self.ringed)
    }
}

/// A cell's box: at its column's place less the sideways scroll, the row's height, padded
/// `space-3` at the sides, its content centred on the line and at the column's side.
pub(super) fn place(
    el: Stateful<Div>,
    span: Span,
    frame: &Frame,
    column: &Column,
    theme: &Theme,
) -> Stateful<Div> {
    el.absolute()
        .top_0()
        .bottom_0()
        .left(span.x - frame.scroll_x)
        .w(span.width)
        .px(theme.space.s3)
        .flex()
        .items_center()
        .when(column.align() == Align::End, |d| d.justify_end())
}

/// Marks the cursor's cell: the active descendant while the grid has focus (`current`), and
/// `ring-focus` inside it while focus came from the keyboard (`ringed`).
pub(super) fn mark_cursor(
    el: Stateful<Div>,
    (current, ringed): (bool, bool),
    theme: &Theme,
) -> Stateful<Div> {
    el.when(current, |d| d.aria_active_descendant())
        .when(ringed, |d| d.shadow(theme.shadow.ring_focus.clone()))
}

/// The body's rows for GPUI's list.
pub(super) struct Rows {
    pub frame: Frame,
    pub columns: Rc<[Column]>,
    pub selected: Option<usize>,
    pub render_cell: RenderCell,
    pub this: WeakEntity<DataTable>,
}

impl Rows {
    /// Body row `ix`: its shown cells in a pressable row, named by its first cell's words (a
    /// row that presses needs a name; its first column says what it is).
    pub fn row(
        &self,
        ix: usize,
        figures: &TypeStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let selected = self.selected == Some(ix);
        let mut name = None;
        let cells: Vec<AnyElement> = self
            .frame
            .shown
            .clone()
            .map(|column| {
                let (label, cell) = self.cell(ix, column, figures, &theme, window, cx);
                if column == 0 {
                    name = Some(label);
                }
                cell
            })
            .collect();
        // Scrolled sideways past the first column: ask for its words alone.
        let name = name.unwrap_or_else(|| (self.render_cell)(ix, 0, window, cx).label().clone());
        let row = div()
            .id(("row", ix))
            .role(Role::Row)
            .aria_label(name)
            .aria_row_index(ix + 1)
            .relative()
            .w_full()
            .h(theme.size.row_table)
            .overflow_hidden()
            .border_b(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .children(cells);
        let state = RowState {
            selected,
            ..RowState::default()
        };
        let this = self.this.clone();
        Press::default()
            .selected(selected)
            .on_click(move |_, _, cx| {
                this.update(cx, |table, cx| table.select(ix, cx)).ok();
            })
            .wire(row, &row_layers(RowKind::Line, state, &theme), window, cx)
            .into_any_element()
    }

    /// The cell at body row `ix` and `column`, and its words.
    fn cell(
        &self,
        ix: usize,
        column: usize,
        figures: &TypeStyle,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> (SharedString, AnyElement) {
        let (Some(&span), Some(c)) = (self.frame.spans.get(column), self.columns.get(column))
        else {
            return (SharedString::default(), div().into_any_element());
        };
        let (label, content) =
            (self.render_cell)(ix, column, window, cx).draw(figures, ix, &self.this, theme);
        let this = self.this.clone();
        let at = GridCursor {
            row: ix + 1,
            column,
        };
        let el = place(div().id(("cell", column)), span, &self.frame, c, theme)
            .debug_selector(move || format!("table-cell-{ix}-{column}"))
            .role(Role::GridCell)
            .aria_label(label.clone())
            .aria_column_index(column)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                this.update(cx, |table, cx| table.point_at(at, window, cx))
                    .ok();
            })
            .child(content);
        let cell = mark_cursor(el, self.frame.cursor_at(ix + 1, column), theme);
        (label, cell.into_any_element())
    }
}
