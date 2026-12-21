//! The roles page's hierarchy (docs/04 §9.4 *Reordering*): the roles, most powerful first, in
//! a list box (one Tab stop, ↑ ↓ between them, Enter or a click selects one); a role the person
//! may move is dragged to its new place (the kit's `reorder`), Move up and Move down in the
//! editor doing the same without a drag; "New role" and the hint under it, and a failed change
//! of the list said under it.

use gpui::{Context, Window};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::roles::RolesModel;
use kizuna_client_view::admin::words as w;
use kizuna_session::Intent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::{Axis, keyed_keys};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowRole, list_item, reorder};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::muted;

use super::roles::{AT_LIST, RolesPage};

impl RolesPage {
    /// The role at row `from` dropped on row `to`: the hierarchy reordered.
    pub(super) fn dropped(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.dragging = None;
        let model = self.feed.model();
        if let Some(order) = model.dragged(from, to) {
            let intent = Intent::Access(AccessIntent::ReorderRoles {
                workspace: model.workspace,
                order,
            });
            self.changes.send_at(AT_LIST, &self.session, intent, cx);
        }
        cx.notify();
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
        let items: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let handle = self.rows.read(cx).handle(i);
                let id = row.id;
                let item = list_item(("role-row", i), row.name.clone())
                    .role(RowRole::Item)
                    .icon(if row.locked { Icon::Lock } else { Icon::Shield })
                    .detail(row.members.clone())
                    .selected(model.selected == Some(i))
                    .accessible_name(row.a11y_label.clone())
                    .focusable(&handle)
                    .on_click(cx.listener(move |p, _, _, cx| p.select(id, cx)));
                let (picked, moved) = (me.clone(), me.clone());
                reorder(("role-drag", i), AT_LIST, i, row.name.clone(), item)
                    .enabled(!row.locked && !row.is_base)
                    .lifted(self.dragging == Some(i))
                    .on_pick(move |from, _, cx| {
                        let _ = picked.update(cx, |p, cx| {
                            p.dragging = Some(from);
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
