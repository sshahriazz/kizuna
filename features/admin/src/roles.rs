//! Roles (§6.3 "Settings: workspace"): the hierarchy, the chosen role's
//! editor and the permission matrix.
//!
//! - **Hierarchy.** Roles from most to least powerful; a role manages the
//!   ones below it. Drag a row to move it, or ⌥⇧↑ / ⌥⇧↓ on the focused one.
//!   Owner stays on top.
//! - **Editor.** The chosen role's name, colour (named swatches), whether
//!   anyone can mention it, and Delete (asks first; Owner and Member can't
//!   be deleted).
//! - **Permission matrix.** Permissions down, roles across, a checkbox in
//!   each cell. The grid is one tab stop: arrows move a cell cursor, Space
//!   (or Enter) toggles. Owner's column is always on.
//!
//! Keys: the list (↑ ↓ choose, ⌥⇧↑ ⌥⇧↓ move), name, colour (← →),
//! the mention switch, Delete role, then the grid.

use std::collections::HashMap;

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role as AxRole, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPrev, TextEditor,
    TextEditorEvent, Theme, TypographyExt, form, typography,
};

use crate::model::{Admin, PERMISSIONS, Swatch, thousands};
use crate::ui::{self, Ask};
use crate::{CellDown, CellLeft, CellRight, CellUp, GRID, MoveRoleDown, MoveRoleUp};

/// The roles list: a roving list that also takes the move keys.
const ROLE_LIST_CONTEXT: &str = "Roving RoleList";

/// A role being dragged to a new place.
#[derive(Clone)]
pub struct DraggedRole {
    from: usize,
    name: SharedString,
}

impl Render for DraggedRole {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors;
        div()
            .px(px(space::S3))
            .py(px(space::S1_5))
            .rounded(px(radius::MD))
            .bg(c.bg_overlay)
            .border_1()
            .border_color(c.border_subtle)
            .type_style(&typography::BODY_STRONG)
            .child(self.name.clone())
    }
}

pub struct Roles {
    admin: Entity<Admin>,
    /// The chosen role (an index into the hierarchy).
    active: usize,
    list: FocusHandle,
    name: Entity<TextEditor>,
    swatches: RovingList,
    mention: FocusHandle,
    delete: FocusHandle,
    grid: FocusHandle,
    /// The matrix's cursor: (permission, role).
    cell: (usize, usize),
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
    people: Vec<&'static mock::Person>,
    _subscriptions: ui::Subs,
}

impl Focusable for Roles {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Roles {
    pub fn new(admin: Entity<Admin>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextEditor::single_line("Role name", cx));
        let renamed = cx.subscribe_in(&name, window, |v, _, e: &TextEditorEvent, _, cx| {
            if matches!(e, TextEditorEvent::Changed) {
                v.rename(cx);
            }
        });
        let observed = cx.observe(&admin, |_, _, cx| cx.notify());
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:Roles", cx);
        let grid = cx.focus_handle().tab_stop(true);
        focus::name(&grid, "grid:Permissions", cx);
        let mut view = Self {
            admin,
            active: 0,
            list,
            name,
            swatches: RovingList::new(
                Swatch::ALL.iter().map(|s| s.label().into()).collect(),
                true,
                cx,
            ),
            mention: cx.focus_handle().tab_stop(true),
            delete: cx.focus_handle().tab_stop(true),
            grid,
            cell: (0, 0),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
            people: mock::channel_members("general"),
            _subscriptions: vec![renamed, observed],
        };
        view.choose(1, window, cx);
        view
    }

    /// The roles' names, in hierarchy order.
    #[must_use]
    pub fn order(&self, cx: &App) -> Vec<SharedString> {
        self.admin
            .read(cx)
            .roles
            .iter()
            .map(|r| r.name.clone())
            .collect()
    }

    /// The chosen role's index.
    #[must_use]
    pub fn active(&self) -> usize {
        self.active
    }

    /// The matrix's cursor: (permission, role).
    #[must_use]
    pub fn cell(&self) -> (usize, usize) {
        self.cell
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    /// Chooses role `ix`: the editor shows it.
    pub fn choose(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.admin.read(cx).roles.len();
        self.active = ix.min(len.saturating_sub(1));
        let Some(role) = self.admin.read(cx).roles.get(self.active).cloned() else {
            return;
        };
        let owner = role.is_owner();
        self.name.update(cx, |f, cx| {
            if f.editor().plain_text() != role.name.as_ref() {
                f.update_editor(cx, |e| {
                    e.clear();
                    e.insert_text(&role.name);
                });
            }
            f.set_disabled(owner, window, cx);
        });
        self.swatches.select(role.colour.index());
        cx.notify();
    }

    fn rename(&mut self, cx: &mut Context<Self>) {
        let text = self.name.read(cx).editor().plain_text().trim().to_owned();
        let active = self.active;
        self.admin.update(cx, |a, cx| {
            if let Some(role) = a.roles.get_mut(active)
                && !text.is_empty()
                && !role.is_owner()
                && role.name.as_ref() != text
            {
                role.name = text.into();
                cx.notify();
            }
        });
    }

    fn set_colour(&mut self, ix: usize, cx: &mut Context<Self>) {
        let active = self.active;
        let Some(swatch) = Swatch::ALL.get(ix).copied() else {
            return;
        };
        self.admin.update(cx, |a, cx| {
            let Some(role) = a.roles.get_mut(active) else {
                return;
            };
            if role.colour == swatch {
                return;
            }
            let before = role.colour.label().to_owned();
            role.colour = swatch;
            let name = role.name.clone();
            a.record(
                "Updated role",
                &name,
                vec![("Colour", before, swatch.label().to_owned())],
            );
            cx.notify();
        });
    }

    fn toggle_mention(&mut self, cx: &mut Context<Self>) {
        let active = self.active;
        self.admin.update(cx, |a, cx| {
            let Some(role) = a.roles.get_mut(active) else {
                return;
            };
            role.mentionable = !role.mentionable;
            let (on, name) = (role.mentionable, role.name.clone());
            let onoff = |b: bool| if b { "On" } else { "Off" }.to_owned();
            a.record(
                "Updated role",
                &name,
                vec![("Mentionable", onoff(!on), onoff(on))],
            );
            cx.notify();
        });
    }

    /// Moves role `from` to `to` (Owner stays on top); the chosen role
    /// follows it.
    pub fn move_role(
        &mut self,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.admin.update(cx, |a, cx| {
            let at = a.move_role(from, to);
            cx.notify();
            at
        });
        self.choose(at, window, cx);
    }

    /// Asks, then deletes the chosen role.
    pub fn delete_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(role) = self.admin.read(cx).roles.get(self.active).cloned() else {
            return;
        };
        if !role.deletable() {
            return;
        }
        let n = self.admin.read(cx).count_with(&role.id, &self.people);
        let who = if n == 1 {
            "The 1 person who has it loses".to_owned()
        } else {
            format!("The {} people who have it lose", thousands(n))
        };
        let ask = Ask::new(
            format!("Delete the {} role?", role.name),
            format!(
                "{who} its permissions, and channels drop its overwrites. This can't be undone."
            ),
            "Delete role",
        );
        let id = role.id.clone();
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, window, cx| {
                v.admin.update(cx, |a, cx| {
                    a.delete_role(&id);
                    cx.notify();
                });
                let at = v.active;
                v.choose(at, window, cx);
                let len = v.admin.read(cx).roles.len();
                v.cell.1 = v.cell.1.min(len.saturating_sub(1));
            },
        );
    }

    fn step_cell(&mut self, dr: isize, dc: isize, cx: &mut Context<Self>) {
        let cols = self.admin.read(cx).roles.len();
        let (r, c) = self.cell;
        self.cell = (
            r.saturating_add_signed(dr).min(PERMISSIONS.len() - 1),
            c.saturating_add_signed(dc).min(cols.saturating_sub(1)),
        );
        cx.notify();
    }

    /// Toggles the cell under the cursor (not in Owner's column).
    pub fn toggle_cell(&mut self, cx: &mut Context<Self>) {
        let (perm, role) = self.cell;
        self.admin.update(cx, |a, cx| {
            a.toggle_perm(role, perm);
            cx.notify();
        });
    }

    fn hierarchy(
        &self,
        counts: &HashMap<SharedString, usize>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme.colors;
        let roles = self.admin.read(cx).roles.clone();
        let len = roles.len();
        let rows: Vec<_> = roles
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let active = i == self.active;
                let owner = r.is_owner();
                let n = counts.get(&r.id).copied().unwrap_or(0);
                let members = if n == 1 {
                    "1 member".to_owned()
                } else {
                    format!("{} members", thousands(n))
                };
                div()
                    .id(("role", i))
                    .debug_selector(move || format!("role-{i}"))
                    .role(AxRole::ListBoxOption)
                    .aria_label(format!("{}, {members}", r.name))
                    .aria_selected(active)
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(len)
                    .when(active, |d| d.aria_active_descendant().bg(c.bg_selected))
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S2))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(c.bg_hover))
                    .when(!owner, |d| {
                        d.on_drag(
                            DraggedRole {
                                from: i,
                                name: r.name.clone(),
                            },
                            |dragged, _, _, cx| cx.new(|_| dragged.clone()),
                        )
                    })
                    .drag_over::<DraggedRole>(move |style, _, _, _| {
                        style.border_t_2().border_color(c.accent_solid)
                    })
                    .on_drop(cx.listener(move |v, dragged: &DraggedRole, window, cx| {
                        v.move_role(dragged.from, i, window, cx);
                    }))
                    .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                        if let ClickEvent::Mouse(_) = e {
                            v.choose(i, w, cx);
                            w.focus(&v.list, cx);
                        }
                    }))
                    .child(
                        div()
                            .w(px(12.0))
                            .text_color(c.text_muted)
                            .type_style(&typography::SMALL)
                            .child(if owner { "" } else { "⠿" }),
                    )
                    .child(
                        div()
                            .size(px(10.0))
                            .rounded_full()
                            .bg(r.colour.color(theme)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .type_style(&typography::BODY)
                            .text_color(c.text_primary)
                            .child(r.name.clone()),
                    )
                    .when(owner, |d| d.child(icon::icon(Icon::Lock, c.text_muted)))
                    .child(ui::muted(members, theme))
            })
            .collect();
        div()
            .id("role-list")
            .track_focus(&self.list)
            .key_context(ROLE_LIST_CONTEXT)
            .role(AxRole::ListBox)
            .aria_label("Roles, most powerful first")
            .flex()
            .flex_col()
            .gap(px(space::S0_5))
            .p(px(space::S1))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .focus_glow_on(theme, c.bg_app)
            .on_action(cx.listener(|v, _: &SelectNext, w, cx| {
                let next = v.active + 1;
                v.choose(next, w, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectPrev, w, cx| {
                let prev = v.active.saturating_sub(1);
                v.choose(prev, w, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectFirst, w, cx| v.choose(0, w, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, w, cx| v.choose(usize::MAX, w, cx)))
            .on_action(cx.listener(|v, _: &MoveRoleUp, w, cx| {
                let at = v.active;
                if at > 1 {
                    v.move_role(at, at - 1, w, cx);
                }
            }))
            .on_action(cx.listener(|v, _: &MoveRoleDown, w, cx| {
                let at = v.active;
                v.move_role(at, at + 1, w, cx);
            }))
            .children(rows)
    }

    fn editor(&mut self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let Some(role) = self.admin.read(cx).roles.get(self.active).cloned() else {
            return div();
        };
        let swatches: Vec<_> = Swatch::ALL
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let on = *s == role.colour;
                let handle = self.swatches.handle(i);
                div()
                    .id(("swatch", i))
                    .track_focus(&handle)
                    .role(AxRole::RadioButton)
                    .aria_label(s.label())
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(Swatch::ALL.len())
                    .size(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(if on {
                        c.text_primary
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .focus_glow_on(theme, c.bg_app)
                    .on_click(cx.listener(move |v, _, _, cx| v.set_colour(i, cx)))
                    .child(
                        div()
                            .size(px(20.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(s.color(theme))
                            .when(on, |d| {
                                d.child(icon::icon(Icon::Check, c.text_on_avatar).size(px(12.0)))
                            }),
                    )
            })
            .collect();
        let swatches = focus::roving(
            div()
                .id("role-colour")
                .role(AxRole::RadioGroup)
                .aria_label("Colour")
                .flex()
                .gap(px(space::S1))
                .children(swatches),
            Axis::Horizontal,
            |v: &mut Self| &mut v.swatches,
            |v, i, _, cx| v.set_colour(i, cx),
            cx,
        );
        let deletable = role.deletable();
        let why = if role.is_owner() {
            "The Owner role can't be renamed or deleted; it always has every permission."
        } else if role.id == "member" {
            "Everyone has Member, so it can't be deleted."
        } else {
            "People who have it lose its permissions."
        };
        ui::card(theme)
            .p(px(space::S4))
            .gap(px(space::S4))
            .flex_1()
            .min_w_0()
            .child(ui::section(
                "role-editor-title",
                format!("Edit {}", role.name),
                theme,
            ))
            .child(form::field("Name", self.name.clone(), theme))
            .child(form::field("Colour", swatches, theme))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(
                        switch(
                            "role-mention",
                            "Anyone can mention this role",
                            role.mentionable,
                            &self.mention,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.toggle_mention(cx))),
                    )
                    .child(ui::muted(
                        format!("@{} notifies everyone who has it.", role.name),
                        theme,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(space::S1))
                    .child(
                        button(
                            "delete-role",
                            "Delete role",
                            ButtonStyle::Danger,
                            &self.delete,
                            theme,
                        )
                        .disabled(!deletable)
                        .on_click(cx.listener(|v, _, w, cx| v.delete_active(w, cx))),
                    )
                    .child(ui::muted(why, theme)),
            )
    }

    fn matrix(
        &self,
        window: &Window,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = theme.colors;
        let roles = self.admin.read(cx).roles.clone();
        let focused = self.grid.is_focused(window);
        let label_w = px(180.0);
        let header = div()
            .id("grid-header")
            .role(AxRole::Row)
            .aria_row_index(1)
            .flex()
            .items_end()
            .border_b_1()
            .border_color(c.border_subtle)
            .pb(px(space::S1))
            .child(div().w(label_w).flex_none())
            .children(roles.iter().enumerate().map(|(i, r)| {
                div()
                    .id(("grid-role", i))
                    .role(AxRole::ColumnHeader)
                    .aria_label(r.name.clone())
                    .aria_column_index(i + 2)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S0_5))
                    .child(div().size(px(8.0)).rounded_full().bg(r.colour.color(theme)))
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .type_style(&typography::CAPTION)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c.text_secondary)
                            .child(r.name.clone()),
                    )
            }));
        let rows = PERMISSIONS.iter().enumerate().map(|(p, perm)| {
            div()
                .id(("grid-row", p))
                .role(AxRole::Row)
                .aria_row_index(p + 2)
                .flex()
                .items_center()
                .h(px(32.0))
                .when(p > 0, |d| d.border_t_1().border_color(c.border_subtle))
                .child(
                    div()
                        .id(("grid-perm", p))
                        .role(AxRole::RowHeader)
                        .aria_label(*perm)
                        .w(label_w)
                        .flex_none()
                        .type_style(&typography::SMALL)
                        .text_color(c.text_primary)
                        .child(*perm),
                )
                .children(roles.iter().enumerate().map(|(r, role)| {
                    let on = role.has(p);
                    let owner = role.is_owner();
                    let here = self.cell == (p, r);
                    let check = div()
                        .size(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::SM))
                        .border_1()
                        .border_color(if on { c.accent_solid } else { c.border_control })
                        .when(on, |d| {
                            d.bg(c.accent_solid)
                                .child(icon::icon(Icon::Check, c.text_on_accent).size(px(12.0)))
                        })
                        .when(owner, |d| d.opacity(0.4));
                    div()
                        .id(("cell", p * 32 + r))
                        .debug_selector(move || format!("cell-{p}-{r}"))
                        .role(AxRole::CheckBox)
                        .aria_label(format!("{perm}, {}", role.name))
                        .aria_toggled(if on { Toggled::True } else { Toggled::False })
                        .aria_column_index(r + 2)
                        .a11y_synthetic_children(move |b| {
                            if owner {
                                b.parent_node().set_disabled();
                            }
                        })
                        .when(here, |d| d.aria_active_descendant())
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::SM))
                        .when(here && focused, |d| {
                            d.bg(c.bg_hover).border_2().border_color(c.focus_ring)
                        })
                        .when(!owner, |d| d.cursor_pointer().hover(|s| s.bg(c.bg_hover)))
                        .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                            if let ClickEvent::Mouse(_) = e {
                                v.cell = (p, r);
                                v.toggle_cell(cx);
                                w.focus(&v.grid, cx);
                            }
                        }))
                        .child(check)
                }))
        });
        div()
            .id("permission-grid")
            .track_focus(&self.grid)
            .key_context(GRID)
            .role(AxRole::Grid)
            .aria_label("Permissions by role")
            .aria_row_count(PERMISSIONS.len() + 1)
            .aria_column_count(roles.len() + 1)
            .flex()
            .flex_col()
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .bg(c.bg_raised)
            .focus_glow_on(theme, c.bg_raised)
            .on_action(cx.listener(|v, _: &CellUp, _, cx| v.step_cell(-1, 0, cx)))
            .on_action(cx.listener(|v, _: &CellDown, _, cx| v.step_cell(1, 0, cx)))
            .on_action(cx.listener(|v, _: &CellLeft, _, cx| v.step_cell(0, -1, cx)))
            .on_action(cx.listener(|v, _: &CellRight, _, cx| v.step_cell(0, 1, cx)))
            .on_click(cx.listener(|v, e: &ClickEvent, _, cx| {
                if let ClickEvent::Keyboard(_) = e {
                    v.toggle_cell(cx);
                }
            }))
            .child(header)
            .children(rows)
    }
}

impl Render for Roles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.swatches.sync(window);
        let theme = cx.theme().clone();
        let mut counts: HashMap<SharedString, usize> = HashMap::new();
        {
            let admin = self.admin.read(cx);
            for p in &self.people {
                if admin.standing(p.id) == crate::model::Standing::Removed {
                    continue;
                }
                for r in admin.roles_of(p) {
                    *counts.entry(r).or_default() += 1;
                }
            }
        }
        let hierarchy = self.hierarchy(&counts, &theme, cx);
        let editor = self.editor(&theme, cx);
        let matrix = self.matrix(window, &theme, cx);
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(ui::title(
                "roles",
                "Roles",
                "Roles decide what people can do. A role can manage the roles below it.",
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .w(px(280.0))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(space::S2))
                            .child(ui::section("hierarchy-title", "Hierarchy", &theme))
                            .child(hierarchy)
                            .child(ui::muted(
                                "Drag to reorder, or press ⌥⇧↑ / ⌥⇧↓. Owner stays on top.",
                                &theme,
                            )),
                    )
                    .child(editor),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(ui::section("matrix-title", "Permissions", &theme))
                    .child(ui::muted(
                        "Arrows move between cells; Space turns a permission on or off.",
                        &theme,
                    ))
                    .child(matrix),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.roles", "roles", cx)
                    .empty(
                        Icon::Users,
                        "No roles yet",
                        "Create a role to give people permissions.",
                    )
                    .denied(
                        "Changing roles needs the Manage roles permission. Ask a workspace admin.",
                    )
                    .child(ui::body("roles-scroll", &self.scroll, content)),
            )
            .children(self.dialog.render())
    }
}
