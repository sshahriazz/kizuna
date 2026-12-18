//! Delete your account? (slice 14.2; the sample's dialog; docs/04 §9.9 alert dialog, §12.2):
//! the day it would happen, "To confirm, type “delete my account”.", the field, then Cancel
//! (focus starts in the field) and the danger button. Typed wrong, the field says so; typed
//! right, it waits for the server (busy); refused (workspaces they own need a new owner first,
//! the server's words naming them), the dialog says why and stays.

use gpui::{AppContext as _, Context, Entity, Focusable as _, Window};
use kizuna_client_engine::ComplianceIntent;
use kizuna_client_view::settings::privacy::{confirm_line, confirms};
use kizuna_client_view::settings::words;
use kizuna_session::{BackendError, CommandId, Outcome as Sent};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::overlay::{Dialog, Kind, Outcome, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;

use super::privacy::PrivacyPage;

/// The deletion asked for: the command on its way, and why the last try failed.
#[derive(Debug, Default)]
pub(crate) struct Erasing {
    sent: Option<CommandId>,
    failure: Option<String>,
}

/// What was typed in `field`.
fn typed(field: &Entity<TextField>, cx: &App) -> String {
    field.read(cx).editor().read(cx).editor().plain_text()
}

impl PrivacyPage {
    /// The question.
    pub(super) fn ask_erase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.erasing = Erasing::default();
        let body_text = self.model().delete_body.clone();
        let field = cx.new(|cx| TextField::single_line(words::DELETE_FIELD, cx));
        let first = field.read(cx).focus_handle(cx);
        let page = cx.weak_entity();
        let (shown, pressed) = (page.clone(), page);
        let (in_body, in_press) = (field.clone(), field);
        self.dialog.open(
            Kind::Dialog,
            |p: &mut Self| &mut p.dialog,
            move |_, cx| {
                Dialog::new(words::DELETE_TITLE, cx)
                    .alert()
                    .body(move |_, cx| {
                        let failure = shown
                            .upgrade()
                            .and_then(|p| p.read(cx).erasing.failure.clone());
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s3)
                            .child(a11y::text("delete-body", body_text.clone()))
                            .child(a11y::text("delete-confirm-line", confirm_line()))
                            .child(FormField::text("delete-field", &in_body))
                            .children(failure.map(|f| inline_error("delete-failed", f)))
                            .into_any_element()
                    })
                    .actions(
                        [
                            dialog_action("delete-cancel", words::CANCEL).safe(),
                            dialog_action("delete-confirm", words::DELETE)
                                .variant(ButtonStyle::Danger)
                                .on_press(move |_, cx| {
                                    let confirm = typed(&in_press, cx);
                                    pressed
                                        .update(cx, |p, cx| p.erase(confirm, &in_press, cx))
                                        .unwrap_or(Outcome::Stay)
                                }),
                        ],
                        cx,
                    )
                    .focus_first(&first)
            },
            window,
            cx,
        );
    }

    /// "Delete my account" pressed with `confirm` typed.
    fn erase(
        &mut self,
        confirm: String,
        field: &Entity<TextField>,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let editor = field.read(cx).editor().clone();
        if !confirms(&confirm) {
            let line: SharedString = confirm_line().into();
            editor.update(cx, |e, cx| e.set_error(Some(line), cx));
            return Outcome::Stay;
        }
        editor.update(cx, |e, cx| e.set_error(None, cx));
        self.erasing.failure = None;
        let outcome = self.intent(ComplianceIntent::RequestAccountErasure { confirm }, cx);
        cx.notify();
        match outcome {
            Sent::Sent(id) => {
                self.erasing.sent = Some(id);
                Outcome::Busy
            }
            Sent::Refused(why) => {
                self.erasing.failure = Some(why.message().to_owned());
                Outcome::Stay
            }
            _ => Outcome::Close,
        }
    }

    /// The server answered command `id`: if it was the deletion, the dialog closes (scheduled:
    /// the page says when) or says why not.
    pub(super) fn erase_answered(
        &mut self,
        id: CommandId,
        error: Option<&BackendError>,
        cx: &mut Context<Self>,
    ) {
        if self.erasing.sent != Some(id) {
            return;
        }
        self.erasing.sent = None;
        self.erasing.failure = error.map(|e| e.message().to_owned());
        let done = error.is_none();
        if let Some(dialog) = self.dialog.view().cloned() {
            dialog.update(cx, |d, cx| d.finish(done, cx));
        }
        cx.notify();
    }
}
