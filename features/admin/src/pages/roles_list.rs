//! The roles page's hierarchy (docs/04 §9.4 *Reordering*): the roles, most powerful first, each
//! with its colour dot, in a list box (one Tab stop, ↑ ↓ between them, Enter or a click selects
//! one); a role the person may move is dragged to its new place (the kit's `reorder`), or moved
//! one place with ⌥⇧↑ ⌥⇧↓ (v1's keys; it becomes the selected role and focus follows it), Move
//! up and Move down in the editor doing the same; the moved role shows the drop tint once it
//! stands in its new place. "New role" and the hint under it, and a failed change of the list
//! said under it.

use gpui::{Context, Window};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::roles::RolesModel;
use kizuna_client_view::admin::words as w;
use kizuna_session::Intent;
use kizuna_ui_kit::badge::role_dot;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::{Axis, keyed_keys};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::{Icon, IconColor, IconSize, icon};
use kizuna_ui_kit::list_item::{RowRole, list_item, reorder};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::muted;

use super::roles::{AT_LIST, RolesPage};
use crate::{MoveRoleDown, MoveRoleUp, ROLE_LIST};

impl RolesPage {
    /// The role at row `from` dropped on row `to`: the hierarchy reordered.
    pub(super) fn dropped(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.dragging = None;
        let model = self.feed.model();
        let role = model.rows.get(from).map(|r| r.id);
        if let (Some(order), Some(role)) = (model.dragged(from, to), role) {
            let intent = Intent::Access(AccessIntent::ReorderRoles {
                workspace: model.workspace,
                order,
            });
            self.changes.send_at(AT_LIST, &self.session, intent, cx);
            (self.landing, self.follow) = (Some((role, to)), false);
        }
        cx.notify();
    }

    /// ⌥⇧↑ or ⌥⇧↓ on the hierarchy: the focused role (else the selected one) moves one place
    /// `up` or down, unless it can't (the base role, a role at or above yours, or one past
    /// it); it becomes the selected role, and focus follows it to its new place.
    fn move_by_key(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        let Some(at) = self.rows.read(cx).focused(window).or(model.selected) else {
            return;
        };
        let Some(row) = model.rows.get(at) else {
            return;
        };
        if row.locked || row.is_base {
            return;
        }
        let Some(order) = model.moved(row.id, up) else {
            return;
        };
        let to = if up { at - 1 } else { at + 1 };
        let intent = Intent::Access(AccessIntent::ReorderRoles {
            workspace: model.workspace,
            order,
        });
        self.changes.send_at(AT_LIST, &self.session, intent, cx);
        (self.landing, self.follow) = (Some((row.id, to)), true);
        self.select(row.id, cx);
    }

    /// Focus follows a role moved by keys once it stands in its new place.
    fn follow_moved(&mut self, model: &RolesModel, window: &mut Window, cx: &mut Context<Self>) {
        let Some((role, to)) = self.landing.filter(|_| self.follow) else {
            return;
        };
        if model.rows.get(to).map(|r| r.id) != Some(role) {
            return;
        }
        self.follow = false;
        let inside = self.rows.read(cx).focused(window).is_some();
        if inside {
            self.rows.update(cx, |rows, cx| rows.focus(to, window, cx));
        }
    }

    pub(super) fn hierarchy(
        &mut self,
        model: &RolesModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let labels: Vec<SharedString> = model
            .rows
            .iter()
            .map(|r| r.a11y_label.clone().into())
            .collect();
        let selected = model.selected.unwrap_or(0);
        // A drag that ended outside the list (or with Esc) leaves no slot behind.
        if !cx.has_active_drag() {
            self.dragging = None;
        }
        let me = cx.weak_entity();
        self.rows.update(cx, |rows, cx| {
            if rows.labels() != labels.as_slice() {
                rows.set_labels(labels, cx);
            }
            rows.select(selected);
            rows.sync(window);
        });
        self.follow_moved(model, window, cx);
        let landing = self.landing;
        let items: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let handle = self.rows.read(cx).handle(i);
                let id = row.id;
                let item = list_item(("role-row", i), row.name.clone())
                    .role(RowRole::Item)
                    .leading(dot(row.colour, cx))
                    .detail(row.members.clone())
                    .when(row.locked, |item| {
                        item.end(
                            icon(Icon::Lock)
                                .icon_size(IconSize::Sm)
                                .color(IconColor::Muted),
                        )
                    })
                    .selected(model.selected == Some(i))
                    .accessible_name(row.a11y_label.clone())
                    .focusable(&handle)
                    .on_click(cx.listener(move |p, _, _, cx| p.select(id, cx)));
                let (picked, moved) = (me.clone(), me.clone());
                reorder(("role-drag", i), AT_LIST, i, row.name.clone(), item)
                    .enabled(!row.locked && !row.is_base)
                    .lifted(self.dragging == Some(i))
                    .dropped(landing == Some((id, i)))
                    .on_pick(move |from, _, cx| {
                        let _ = picked.update(cx, |p, cx| {
                            p.dragging = Some(from);
                            p.landing = None;
                            cx.notify();
                        });
                    })
                    .on_move(move |from, to, _, cx| {
                        let _ = moved.update(cx, |p, cx| p.dropped(from, to, cx));
                    })
                    .into_any_element()
            })
            .collect();
        let list = keyed_keys(
            div()
                .id("roles-hierarchy")
                .role(Role::ListBox)
                .aria_label(SharedString::new_static(w::HIERARCHY))
                .flex()
                .flex_col()
                .children(items),
            Axis::Vertical,
            &self.rows,
        );
        // ⌥⇧↑ ⌥⇧↓ in the list's own key context, around the kit's arrows.
        let list = div()
            .key_context(ROLE_LIST)
            .on_action(cx.listener(|p, _: &MoveRoleUp, window, cx| {
                p.move_by_key(true, window, cx);
            }))
            .on_action(cx.listener(|p, _: &MoveRoleDown, window, cx| {
                p.move_by_key(false, window, cx);
            }))
            .child(list);
        let new_role = button("roles-new", w::NEW_ROLE)
            .icon(Icon::Plus)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops.new_role)
            .disabled(!model.create.yes)
            .on_click(cx.listener(|p, _, _, cx| p.create(cx)));
        let new_role = match model.create.why {
            Some(why) => new_role.reason(why),
            None => new_role,
        };
        section(AT_LIST, w::HIERARCHY)
            .child(panel().child(list))
            .children(self.changes.error_at(AT_LIST, "roles-list-failed"))
            .child(div().flex().child(new_role))
            .child(muted(w::HIERARCHY_HINT).readable("roles-hierarchy-hint"))
            .into_any_element()
    }
}

/// A role's colour dot, centred where a row's icon goes so the names line up.
fn dot(colour: Option<u32>, cx: &gpui::App) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex_none()
        .size(theme.size.icon_md)
        .flex()
        .items_center()
        .justify_center()
        .child(role_dot(colour, theme))
        .into_any_element()
}
