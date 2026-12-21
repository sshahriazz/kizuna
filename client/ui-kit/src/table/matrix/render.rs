//! Drawing the permission matrix (docs/04 §9.4): the roles' header row (`caption`,
//! `text-muted`, `lock` at `size-icon-sm` after a locked role's name) with a `line-divider` rule
//! in `border-subtle` under it, then a `size-row-table` row per permission (its name in `small`,
//! `text-primary`, `size-label-column` wide), split by the same rules. Each cell is a checkbox
//! filling its cell: the box as the checkbox component draws it, the cell `bg-hover` under the
//! pointer and at the cursor while the grid has focus, with `ring-focus` inside while focus came
//! from the keyboard. The names' column stays put while the roles scroll sideways: a copy of it
//! on the panel's `bg-raised` is drawn over the grid's left edge, taking the pointer but not
//! the wheel, and heard by no one (the grid's own row headers are).

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use super::{MatrixCursor, PermissionMatrix};
use crate::badge::role_dot;
use crate::choice::{choice_box, live_mark, mark_in_cell};
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::press::{self, Layers, Paint, Press};
use crate::traits::{Clickable as _, Disableable as _, ToggleState, Toggleable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _, focus, scroll};

/// Whether the grid has focus, and whether that focus came from the keyboard.
#[derive(Debug, Clone, Copy)]
struct Focus {
    focused: bool,
    ringed: bool,
}

impl PermissionMatrix {
    /// The roles across the top, after the permissions' column.
    fn header(&self, theme: &Theme) -> AnyElement {
        let roles = self.roles.iter().enumerate().map(|(r, role)| {
            div()
                .id(("role", r))
                .role(Role::ColumnHeader)
                .aria_label(role.name().clone())
                .aria_column_index(r + 1)
                .when(role.is_locked(), |d| {
                    d.aria_description("Can't be changed here")
                })
                .flex_1()
                .min_w(theme.size.matrix_column)
                .px(theme.space.s1)
                .flex()
                .items_center()
                .justify_center()
                .gap(theme.space.s1)
                .child(role_dot(role.role_colour(), theme.colors.bg_raised, theme))
                .child(div().min_w_0().truncate().child(role.name().clone()))
                .when(role.is_locked(), |d| {
                    d.child(
                        icon(Icon::Lock)
                            .icon_size(IconSize::Sm)
                            .color(IconColor::Muted),
                    )
                })
        });
        div()
            .id("roles")
            .role(Role::Row)
            .aria_row_index(0)
            .flex()
            .items_center()
            .h(theme.size.row_line)
            .border_b(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .type_style(&theme.text.caption)
            .text_color(theme.colors.text_muted)
            // The corner, over the permissions' names.
            .child(div().flex_none().w(theme.size.label_column))
            .children(roles)
            .into_any_element()
    }

    /// The names' column drawn again over the grid's left edge, so it stays put while the
    /// roles scroll sideways: the header's corner, then each permission's name at its row's
    /// height and rule. It takes the pointer from the cells under it, not the wheel, and is
    /// heard by no one (each row's own header is).
    fn names(&self, theme: &Theme) -> AnyElement {
        let rule = |d: gpui::Div| {
            d.flex_none()
                .border_b(theme.line.divider)
                .border_color(theme.colors.border_subtle)
        };
        let names = self.permissions.iter().map(|name| {
            rule(div())
                .h(theme.size.row_table)
                .flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .px(theme.space.s3)
                        .line_clamp(2)
                        .type_style(&theme.text.small)
                        .text_color(theme.colors.text_primary)
                        .child(name.clone()),
                )
        });
        div()
            .id("permission-names")
            .debug_selector(|| "matrix-names".into())
            .absolute()
            .top_0()
            .left_0()
            .w(theme.size.label_column)
            .flex()
            .flex_col()
            .bg(theme.colors.bg_raised)
            .block_mouse_except_scroll()
            .child(rule(div()).h(theme.size.row_line))
            .children(names)
            .into_any_element()
    }

    /// Permission `p`'s row: its name, then a cell per role.
    fn row(
        &self,
        p: usize,
        at: Focus,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.permissions.get(p).cloned().unwrap_or_default();
        let cells: Vec<AnyElement> = (0..self.roles.len())
            .map(|role| {
                let cell = MatrixCursor {
                    permission: p,
                    role,
                };
                self.cell(cell, at, theme, window, cx)
            })
            .collect();
        div()
            .id(("permission", p))
            .role(Role::Row)
            .aria_row_index(p + 1)
            .flex()
            .items_center()
            .h(theme.size.row_table)
            .border_b(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .child(
                div()
                    .id(("permission-name", p))
                    .role(Role::RowHeader)
                    .aria_label(name.clone())
                    .aria_column_index(0)
                    .flex_none()
                    .w(theme.size.label_column)
                    .px(theme.space.s3)
                    // A long name wraps onto a second line rather than being cut.
                    .line_clamp(2)
                    .type_style(&theme.text.small)
                    .text_color(theme.colors.text_primary)
                    .child(name),
            )
            .children(cells)
            .into_any_element()
    }

    /// The cell at `cell`: a grid cell holding a checkbox that fills it.
    fn cell(
        &self,
        cell: MatrixCursor,
        at: Focus,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let MatrixCursor { permission, role } = cell;
        let Some(r) = self.roles.get(role) else {
            return div().into_any_element();
        };
        let name = self
            .permissions
            .get(permission)
            .cloned()
            .unwrap_or_default();
        let label = SharedString::from(format!("{name}, {}", r.name()));
        let value = ToggleState::from(self.is_granted(permission, role));
        let locked = self.is_locked(permission, role);
        let here = self.cursor == cell;
        let (current, ringed) = (here && at.focused, here && at.ringed);
        // Unique in the window: the mark's moment is kept by it.
        let id = ElementId::from(("matrix-check", permission * self.roles.len() + role));
        let mark = live_mark(&id, value, locked, window, cx);
        let status = if locked {
            press::Status::Disabled
        } else {
            press::Status::Ready
        };
        let looks = mark_in_cell(value, theme).resolve(status, theme);
        let part = press::part(choice_box(&id, false, theme), &looks, false, theme).child(mark);
        let check = div()
            .id(id)
            .role(Role::CheckBox)
            .aria_label(label.clone())
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .when(current, |d| d.aria_active_descendant())
            .child(part);
        let check = Press::default()
            .toggle_state(value)
            .disabled(locked)
            .shows_focus(ringed)
            .on_click(cx.listener(move |m, _: &ClickEvent, window, cx| {
                m.click(cell, window, cx);
            }))
            .wire(check, &cell_layers(current, theme), window, cx)
            // The press core drops the ring from a disabled control; the cursor still shows
            // where it is on a locked role's box.
            .when(ringed && locked, |d| {
                d.shadow(theme.shadow.ring_focus.clone())
            });
        div()
            .id(("cell", role))
            .debug_selector(move || format!("matrix-cell-{permission}-{role}"))
            .role(Role::GridCell)
            .aria_label(label)
            .aria_column_index(role + 1)
            .flex_1()
            .min_w(theme.size.matrix_column)
            .h_full()
            .child(check)
            .into_any_element()
    }
}

/// A cell's layers: `bg-hover` at the cursor while the grid has focus (`current`) and under the
/// pointer, standing in its place rather than doubling at the cursor. A ticked box shows
/// pressed; an empty one keeps its fill ([`mark_in_cell`]).
fn cell_layers(current: bool, theme: &Theme) -> Layers {
    let hover = Paint::CLEAR.fill(theme.colors.bg_hover);
    Layers {
        value: if current { hover } else { Paint::CLEAR },
        hover: if current { hover.replacing() } else { hover },
        ..Layers::default()
    }
}

impl Render for PermissionMatrix {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let focused = self.focus.is_focused(window);
        let at = Focus {
            focused,
            ringed: focused && window.last_input_was_keyboard(),
        };
        let label = self.label.clone();
        focus::name_with(&self.focus, || format!("matrix:{label}"), cx);
        let columns = f32::from(u16::try_from(self.roles.len()).unwrap_or(u16::MAX));
        let rows: Vec<AnyElement> = (0..self.permissions.len())
            .map(|p| self.row(p, at, &theme, window, cx))
            .collect();
        div()
            .id("permission-matrix")
            .track_focus(&self.focus)
            .role(Role::Grid)
            .aria_label(self.label.clone())
            .aria_row_count(self.permissions.len() + 1)
            .aria_column_count(self.roles.len() + 1)
            .on_key_down(cx.listener(Self::on_key))
            .relative()
            .w_full()
            .child(
                div()
                    .id("permission-matrix-scroll")
                    .overflow_x_scroll()
                    // An up-and-down wheel goes on to the page around the grid.
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.scroll)
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .min_w(theme.size.label_column + theme.size.matrix_column * columns)
                            .child(self.header(&theme))
                            .children(rows),
                    ),
            )
            .child(self.names(&theme))
            .child(scroll::sideways_scrollbar(
                "permission-matrix-bar",
                &self.scroll,
            ))
    }
}
