//! The selected role's editor (the sample's "Edit Admin"): its name (Save), whether anyone may
//! mention it and whether its holders show apart (switches, applied at once), its colour
//! (coming soon), Move up and Move down, and Delete role, after an alert dialog (focus on
//! Cancel). A role at or above yours shows its values with every control disabled, saying why;
//! the base role keeps its name and place.

use std::rc::Rc;

use gpui::{Context, Window};
use kizuna_client_core::backend::RoleChange;
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::roles::{RoleEditor, RolesModel};
use kizuna_client_view::admin::words as w;
use kizuna_session::Intent;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;

use super::form::{self, FormSpec, Opening};
use super::roles::{AT_EDITOR, RolesPage};
use super::{fill, lock, typed};

impl RolesPage {
    /// Sends `change` to the selected role.
    fn change(&mut self, change: RoleChange, cx: &mut Context<Self>) {
        let intent = Intent::Access(AccessIntent::UpdateRole { change });
        self.changes.send_at(AT_EDITOR, &self.session, intent, cx);
    }

    fn save_name(&mut self, editor: &RoleEditor, cx: &mut Context<Self>) {
        let name = typed(&self.role_name, cx).trim().to_owned();
        if name == editor.name {
            return;
        }
        let mut change = RoleChange::of(editor.id);
        change.name = Some(name);
        self.change(change, cx);
    }

    fn moved(&mut self, editor: &RoleEditor, up: bool, cx: &mut Context<Self>) {
        let model = self.feed.model();
        let Some(order) = model.moved(editor.id, up) else {
            return;
        };
        let at = model.rows.iter().position(|r| r.id == editor.id);
        let intent = Intent::Access(AccessIntent::ReorderRoles {
            workspace: model.workspace,
            order,
        });
        self.changes.send_at(AT_EDITOR, &self.session, intent, cx);
        // The moved role shows the drop tint once it stands in its new place.
        let to = at.map(|at| if up { at.saturating_sub(1) } else { at + 1 });
        (self.landing, self.follow) = (to.map(|to| (editor.id, to)), false);
    }

    /// Delete role: asked first (Cancel focused); the dialog waits for the answer and stays,
    /// saying why, if the role wasn't deleted.
    fn ask_delete(&mut self, editor: &RoleEditor, window: &mut Window, cx: &mut Context<Self>) {
        let role = editor.id;
        let opening = Opening {
            slot: |p: &mut Self| &mut p.dialog,
            asking: |p: &mut Self| &mut p.asking,
            title: editor.delete_title.clone().into(),
            confirm: ("role-delete-confirm", w::DELETE_ROLE, ButtonStyle::Danger),
            spec: FormSpec {
                alert: true,
                about: Some(w::DELETE_ROLE_BODY.into()),
                ..FormSpec::default()
            },
        };
        let send: form::Send<Self> = Rc::new(move |page, _, cx| {
            let intent = Intent::Access(AccessIntent::DeleteRole { role });
            page.changes
                .send_from_dialog(&page.session.clone(), intent, cx)
        });
        form::open(self, opening, send, window, cx);
    }

    /// The editor of the selected role.
    pub(super) fn editor(&mut self, model: &RolesModel, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = model.editor.clone() else {
            return div().into_any_element();
        };
        // Filled for another role, or the role renamed (here or by someone else): the field
        // takes the name, unless the person is changing it.
        let filled = self.named.as_ref();
        if filled.is_none_or(|(id, name)| *id != editor.id || *name != editor.name) {
            let editing = filled.is_some_and(|(id, name)| {
                *id == editor.id && typed(&self.role_name, cx).trim() != name.as_str()
            });
            if !editing {
                fill(&self.role_name, &editor.name, cx);
            }
            if !editing || typed(&self.role_name, cx).trim() == editor.name {
                self.named = Some((editor.id, editor.name.clone()));
            }
        }
        let locked = !editor.may.yes;
        let why = editor.may.why;
        let with_why = |b: kizuna_ui_kit::button::Button| match why {
            Some(why) if locked => b.reason(why),
            _ => b,
        };
        let id = editor.id;
        let mentionable = switch("role-mentionable", w::MENTIONABLE)
            .label_shown(false)
            .toggle_state(editor.mentionable)
            .disabled(locked)
            .focusable(&self.stops.mentionable)
            .on_toggle({
                let me = cx.weak_entity();
                move |on, _, cx| {
                    let _ = me.update(cx, |p, cx| {
                        let mut change = RoleChange::of(id);
                        change.mentionable = Some(on);
                        p.change(change, cx);
                    });
                }
            });
        let hoist = switch("role-hoist", w::HOIST)
            .label_shown(false)
            .toggle_state(editor.hoist)
            .disabled(locked)
            .focusable(&self.stops.hoist)
            .on_toggle({
                let me = cx.weak_entity();
                move |on, _, cx| {
                    let _ = me.update(cx, |p, cx| {
                        let mut change = RoleChange::of(id);
                        change.hoist = Some(on);
                        p.change(change, cx);
                    });
                }
            });
        let colour = select("role-colour", w::ROLE_COLOUR, [option(w::NO_NUMBER)])
            .value(Some(0))
            .disabled(true);
        let name_locked = locked || editor.is_base;
        let save = button("role-save-name", w::SAVE)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops.save_name)
            .disabled(name_locked)
            .on_click({
                let editor = editor.clone();
                cx.listener(move |p, _, _, cx| p.save_name(&editor, cx))
            });
        let up = button("role-up", w::MOVE_UP)
            .icon(Icon::ArrowUp)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops.up)
            .disabled(!editor.move_up)
            .on_click({
                let editor = editor.clone();
                cx.listener(move |p, _, _, cx| p.moved(&editor, true, cx))
            });
        let down = button("role-down", w::MOVE_DOWN)
            .icon(Icon::ArrowDown)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops.down)
            .disabled(!editor.move_down)
            .on_click({
                let editor = editor.clone();
                cx.listener(move |p, _, _, cx| p.moved(&editor, false, cx))
            });
        let delete = button("role-delete", w::DELETE_ROLE)
            .icon(Icon::Trash)
            .variant(ButtonStyle::Danger)
            .focusable(&self.stops.delete)
            .disabled(locked || editor.is_base)
            .on_click({
                let editor = editor.clone();
                cx.listener(move |p, _, window, cx| p.ask_delete(&editor, window, cx))
            });
        let field_locked = lock(&self.role_name, name_locked, cx);
        let name_about = if editor.is_base {
            w::BASE_ROLE_ABOUT
        } else {
            ""
        };
        let mut name_row = setting_row("role-name", w::ROLE_NAME)
            .field(&self.role_name)
            .locked(field_locked);
        if !name_about.is_empty() {
            name_row = name_row.about(name_about);
        }
        let space = cx.theme().space;
        section(AT_EDITOR, editor.heading.clone())
            .child(
                panel()
                    .rows()
                    .child(name_row)
                    .child(
                        setting_row("role-mentionable-row", w::MENTIONABLE)
                            .about(editor.mention_line.clone())
                            .control(mentionable),
                    )
                    .child(
                        setting_row("role-hoist-row", w::HOIST)
                            .about(w::HOIST_ABOUT)
                            .control(hoist),
                    )
                    .child(
                        setting_row("role-colour-row", w::ROLE_COLOUR)
                            .about(w::ROLE_COLOUR_SOON)
                            .control(colour),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(space.s2)
                    .child(with_why(save))
                    .child(with_why(up))
                    .child(with_why(down))
                    .child(with_why(delete)),
            )
            .children(self.changes.error_at(AT_EDITOR, "role-editor-failed"))
            .into_any_element()
    }
}
