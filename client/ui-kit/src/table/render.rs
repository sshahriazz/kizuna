//! Drawing the table (docs/04 §9.4 *Table*): the grid, named and counted for screen readers;
//! the header row, `size-row-line` tall in `caption` `text-muted` with a `line-divider` rule in
//! `border-subtle` under it, staying on top while the body scrolls; then the body on GPUI's
//! list with our scrollbar (9.5). Its width is measured as it is laid out, so the columns on
//! screen are the only ones drawn. Wider than the table, the columns scroll sideways (the
//! wheel, the keys, or the sideways bar along the table's bottom edge).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div, prelude::FluentBuilder as _,
};

use super::body::{Frame, Rows, mark_cursor, place};
use super::grid::GridCursor;
use super::resize::{follow_pointer, handle};
use super::sideways::Across;
use super::state::DataTable;
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::{ActiveTheme as _, OpenContextMenu, Theme, TypographyExt as _, focus, scroll};

/// What a resizable column's header tells screen readers about its keys.
const RESIZE_KEYS: &str = "Alt+ArrowLeft Alt+ArrowRight";

impl DataTable {
    /// The header row: each shown column's name, its sort, and the resize handles.
    fn header(&self, frame: &Frame, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let widths = self.widths_in(theme);
        let cells: Vec<AnyElement> = frame
            .shown
            .clone()
            .map(|column| self.header_cell(column, frame, theme, cx))
            .collect();
        let handles: Vec<AnyElement> = frame
            .shown
            .clone()
            .filter(|&column| self.columns[column].is_resizable())
            .map(|column| {
                let width = widths.get(column).copied().unwrap_or_default();
                handle(
                    column,
                    frame.spans[column],
                    frame.scroll_x,
                    width,
                    &self.drag,
                    theme,
                )
                .into_any_element()
            })
            .collect();
        div()
            .id("header")
            .role(Role::Row)
            .aria_row_index(0)
            .relative()
            .flex_none()
            .w_full()
            .h(theme.size.row_line)
            .overflow_hidden()
            .border_b(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .type_style(&theme.text.caption)
            .text_color(theme.colors.text_muted)
            .children(cells)
            .children(handles)
            .into_any_element()
    }

    /// Column `column`'s header: its name, then `sort` if it sorts (`text-primary` while it is
    /// the sorted column), heard with its sort ("Joined, sorted ascending").
    fn header_cell(
        &self,
        column: usize,
        frame: &Frame,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.columns[column];
        let sorted = self.sort.filter(|&(at, _)| at == column).map(|(_, d)| d);
        let label = match sorted {
            Some(direction) => format!("{}, {}", c.name(), direction.words()).into(),
            None => c.name().clone(),
        };
        let at = GridCursor { row: 0, column };
        let el = place(
            div().id(("header", column)),
            frame.spans[column],
            frame,
            c,
            theme,
        )
        .debug_selector(move || format!("table-header-{column}"))
        .role(Role::ColumnHeader)
        .aria_label(label)
        .aria_column_index(column)
        .gap(theme.space.s1)
        .when(c.is_resizable(), |d| d.aria_keyshortcuts(RESIZE_KEYS))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |table, _, window, cx| table.point_at(at, window, cx)),
        )
        .child(div().min_w_0().truncate().child(c.name().clone()))
        .when(c.is_sortable(), |d| {
            let color = if sorted.is_some() {
                IconColor::Primary
            } else {
                IconColor::Muted
            };
            d.cursor_pointer()
                .child(icon(Icon::Sort).icon_size(IconSize::Sm).color(color))
                .on_click(cx.listener(move |table, _: &ClickEvent, _, cx| {
                    table.press_header(column, cx);
                }))
        });
        mark_cursor(el, frame.cursor_at(0, column), theme).into_any_element()
    }

    /// Measures the table's width as it is laid out; a new width draws it again.
    fn measure(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = Rc::clone(&self.view);
        let table = cx.entity().downgrade();
        canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                if view.get() != Some(width) {
                    view.set(Some(width));
                    cx.defer(move |cx| {
                        table.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }
}

impl Render for DataTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        if theme.size.row_table != self.row_height {
            self.row_height = theme.size.row_table;
            self.list
                .reset_with_uniform_height(self.rows, self.row_height);
        }
        let (laid, view) = self.spans_in(self.view.get(), &theme);
        let total = laid.last().map_or(gpui::Pixels::ZERO, |s| s.right());
        self.max_x = (total - view).max(gpui::Pixels::ZERO);
        self.scroll_x = self.scroll_x.min(self.max_x);
        let focused = self.focus.is_focused(window);
        self.arrive(focused);
        let label = self.label.clone();
        focus::name_with(&self.focus, || format!("table:{label}"), cx);
        let shown = super::column::shown(&laid, self.scroll_x, view);
        let frame = Frame {
            spans: laid.into(),
            shown,
            scroll_x: self.scroll_x,
            cursor: self.cursor(),
            focused,
            ringed: focused && window.last_input_was_keyboard(),
        };
        let header = self.header(&frame, &theme, cx);
        let rows = Rows {
            frame,
            columns: Rc::clone(&self.columns),
            selected: self.selected,
            render_cell: Rc::clone(&self.render_cell),
            this: cx.entity().downgrade(),
        };
        // Numbers and dates: `caption` with tabular figures, made once a frame.
        let figures = theme.text.caption.tabular();
        let body = gpui::list(self.list.clone(), move |ix, window, cx| {
            rows.row(ix, &figures, window, cx)
        })
        .size_full();
        div()
            .id("data-table")
            .track_focus(&self.focus)
            .role(Role::Grid)
            .aria_label(self.label.clone())
            .aria_row_count(self.rows + 1)
            .aria_column_count(self.columns.len())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .text_color(theme.colors.text_primary)
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|table, _: &OpenContextMenu, _, cx| table.cursor_actions(cx)))
            .on_scroll(cx.listener(Self::on_wheel))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .child(scroll::list_scrollbar("data-table-scrollbar", &self.list)),
            )
            .child(self.measure(cx))
            .when(self.max_x > gpui::Pixels::ZERO, |d| {
                let across = Rc::new(Across(cx.entity().downgrade()));
                d.child(scroll::sideways_bar_for("data-table-sideways", across))
            })
            .child(follow_pointer(
                Rc::clone(&self.drag),
                cx.entity().downgrade(),
            ))
    }
}
