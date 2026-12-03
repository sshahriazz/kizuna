//! Settings → Privacy: your data and what you agreed to.
//!
//! - **Export my data**: prepares an archive of everything you've posted
//!   and uploaded ("Preparing your export…", then a link to it).
//! - **Consents**: what you agreed to, and when; switch any off.
//! - **Delete my account**: asks you to type "delete my account" before
//!   its button works; then the account is scheduled for deletion in 30
//!   days, with **Undo** until then.
//!
//! Keys: Export my data (then the link), the consent switches, Delete my
//! account (or Undo). In the dialog: the field, Delete my account (once
//! the words match; Enter in the field too), Cancel.

use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::overlay::{Dialog, Kind, Shape, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::{Severity, banner};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, TextEditor, TextEditorEvent, TypographyExt, form, typography,
};

use crate::common::{self, stop};
use crate::mock::{self, CONSENTS, Consent};

/// What you type to confirm.
pub const CONFIRM_WORDS: &str = "delete my account";
/// How long the mock export takes.
pub const EXPORT_TIME: Duration = Duration::from_secs(2);

/// Where the data export is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Export {
    #[default]
    NotAsked,
    Preparing,
    Ready,
}

/// The export's file name.
#[must_use]
pub fn export_file() -> String {
    format!("kizuna-export-{}.zip", mock::TODAY_ISO)
}

pub struct PrivacySettings {
    export: Export,
    export_button: FocusHandle,
    link: FocusHandle,
    _exporting: Option<Task<()>>,
    /// Each consent, and when it was granted (`None`: not granted).
    consents: Vec<(Consent, Option<SharedString>)>,
    switches: Vec<FocusHandle>,
    scheduled: bool,
    delete_button: FocusHandle,
    undo: FocusHandle,
    dialog: Slot<Dialog>,
    confirm: Option<Entity<DeleteConfirm>>,
    _confirming: Option<Subscription>,
}

impl PrivacySettings {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            export: Export::NotAsked,
            export_button: stop(cx),
            link: stop(cx),
            _exporting: None,
            consents: CONSENTS
                .iter()
                .map(|c| (*c, c.granted.map(SharedString::from)))
                .collect(),
            switches: CONSENTS.iter().map(|_| stop(cx)).collect(),
            scheduled: false,
            delete_button: stop(cx),
            undo: stop(cx),
            dialog: Slot::default(),
            confirm: None,
            _confirming: None,
        }
    }

    #[must_use]
    pub fn export(&self) -> Export {
        self.export
    }

    /// Each consent's id and whether it is granted.
    #[must_use]
    pub fn consents(&self) -> Vec<(&'static str, bool)> {
        self.consents
            .iter()
            .map(|(c, g)| (c.id, g.is_some()))
            .collect()
    }

    /// The account is to be deleted (Undo shows).
    #[must_use]
    pub fn scheduled(&self) -> bool {
        self.scheduled
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    /// The open confirmation's content (tests).
    #[must_use]
    pub fn confirmation(&self) -> Option<&Entity<DeleteConfirm>> {
        self.confirm.as_ref().filter(|_| self.dialog.is_open())
    }

    /// Starts preparing the export (in this mock: ready after [`EXPORT_TIME`]).
    pub fn start_export(&mut self, cx: &mut Context<Self>) {
        if self.export == Export::Preparing {
            return;
        }
        self.export = Export::Preparing;
        self._exporting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EXPORT_TIME).await;
            this.update(cx, |v, cx| {
                v.export = Export::Ready;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn toggle_consent(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some((_, granted)) = self.consents.get_mut(ix) {
            *granted = match granted {
                Some(_) => None,
                None => Some(mock::TODAY.into()),
            };
            cx.notify();
        }
    }

    /// Opens the confirmation (type the words, then delete).
    pub fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = cx.new(|cx| DeleteConfirm::new(window, cx));
        let for_dialog = content.clone();
        self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let d = Dialog::new("Delete your account?", Shape::Centre, cx)
                    .body(format!(
                        "Your account, messages and files will be deleted on {}. Until then you can undo this here.",
                        mock::DELETION_DATE
                    ))
                    .body(format!("To confirm, type \u{201c}{CONFIRM_WORDS}\u{201d}."))
                    .content(for_dialog.clone())
                    .alert();
                let field = for_dialog.read(cx).focus_handle(cx);
                window.focus(&field, cx);
                d
            },
            window,
            cx,
        );
        self._confirming = Some(cx.subscribe_in(
            &content,
            window,
            |v, _, e: &DeleteConfirmEvent, window, cx| {
                v.dialog.close(window, cx);
                v.confirm = None;
                if *e == DeleteConfirmEvent::Confirm {
                    v.scheduled = true;
                    // Undo takes the place of the button that had focus.
                    cx.defer_in(window, |v, window, cx| window.focus(&v.undo, cx));
                }
                cx.notify();
            },
        ));
        self.confirm = Some(content);
    }

    /// Keeps the account.
    pub fn undo_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scheduled = false;
        cx.defer_in(window, |v, window, cx| window.focus(&v.delete_button, cx));
        cx.notify();
    }

    fn export_section(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let link = div()
            .id("export-link")
            .debug_selector(|| "export-link".into())
            .track_focus(&self.link)
            .role(Role::Link)
            .aria_label(format!("Download {}", export_file()))
            .flex()
            .items_center()
            .gap(px(space::S1))
            .rounded(px(radius::SM))
            .px(px(space::S0_5))
            .text_color(c.accent_text)
            .underline()
            .cursor_pointer()
            .focus_glow(&theme)
            .child(icon::icon(Icon::Download, c.accent_text))
            .child(export_file());
        kizuna_ui_kit::focus::name(&self.link, "link:export", cx);
        let status = match self.export {
            Export::NotAsked => None,
            Export::Preparing => Some(
                common::status_line(
                    "export-status",
                    "Preparing your export… We'll keep going if you leave this page.",
                    c.text_secondary,
                )
                .into_any_element(),
            ),
            Export::Ready => Some(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S2))
                    .child(common::status_line(
                        "export-status",
                        "Ready:",
                        c.success_text,
                    ))
                    .child(link)
                    .child(
                        div()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_muted)
                            .child("The link works for 7 days."),
                    )
                    .into_any_element(),
            ),
        };
        common::group(
            "privacy-export",
            "Export my data",
            Some("A copy of your profile, messages and files, as a zip archive."),
            &theme,
        )
        .child(
            div().flex().child(
                button(
                    "export-data",
                    "Export my data",
                    ButtonStyle::Secondary,
                    &self.export_button,
                    &theme,
                )
                .loading(self.export == Export::Preparing)
                .on_click(cx.listener(|v, _, _, cx| v.start_export(cx))),
            ),
        )
        .children(status)
    }
}

impl Render for PrivacySettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let consents: Vec<_> = self
            .consents
            .iter()
            .enumerate()
            .map(|(ix, (consent, granted))| {
                let when = match granted {
                    Some(date) => format!("{} Granted on {date}.", consent.about),
                    None => format!("{} Not granted.", consent.about),
                };
                common::with_hint(
                    switch(
                        ("consent", ix),
                        consent.name,
                        granted.is_some(),
                        &self.switches[ix],
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_consent(ix, cx))),
                    gpui::ElementId::Name(format!("consent-{}-when", consent.id).into()),
                    when,
                    &theme,
                )
            })
            .collect();
        let delete = if self.scheduled {
            div()
                .flex()
                .flex_col()
                .gap(px(space::S2))
                .child(
                    banner(
                        "deletion-scheduled",
                        Severity::Danger,
                        format!(
                            "Your account is scheduled for deletion in 30 days, on {}.",
                            mock::DELETION_DATE
                        ),
                        &theme,
                    )
                    .debug_selector(|| "deletion-scheduled".into())
                    .rounded(px(radius::MD))
                    .border_1()
                    .child(
                        button(
                            "undo-delete",
                            "Undo",
                            ButtonStyle::Secondary,
                            &self.undo,
                            &theme,
                        )
                        .compact()
                        .on_click(cx.listener(|v, _, w, cx| v.undo_delete(w, cx))),
                    ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .child(
                    button(
                        "delete-account",
                        "Delete my account…",
                        ButtonStyle::Danger,
                        &self.delete_button,
                        &theme,
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.confirm_delete(w, cx))),
                )
                .into_any_element()
        };
        let export = self.export_section(cx);
        screen::frame("settings.privacy", "privacy settings", cx)
            .h_auto()
            .child(
                common::body()
                    .child(export)
                    .child(
                        common::group(
                            "privacy-consents",
                            "Consents",
                            Some("What you've agreed to. Switch any off at any time."),
                            &theme,
                        )
                        .children(consents),
                    )
                    .child(
                        common::group(
                            "privacy-delete",
                            "Delete my account",
                            Some(
                                "Deletes your account, your messages and your files after 30 days.",
                            ),
                            &theme,
                        )
                        .child(delete)
                        .child(
                            div()
                                .type_style(&typography::SMALL)
                                .text_color(c.text_muted)
                                .child(kizuna_ui_kit::a11y::text(
                                    "delete-note",
                                    "Workspaces you own need a new owner first.",
                                )),
                        ),
                    ),
            )
            .children(self.dialog.render())
    }
}

// ── the confirmation ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteConfirmEvent {
    Confirm,
    Cancel,
}

/// The delete dialog's content: type the words, then the danger button
/// works.
pub struct DeleteConfirm {
    field: Entity<TextEditor>,
    delete: FocusHandle,
    cancel: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DeleteConfirmEvent> for DeleteConfirm {}

impl Focusable for DeleteConfirm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

impl DeleteConfirm {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Type delete my account", cx).placeholder(CONFIRM_WORDS)
        });
        let sub = cx.subscribe_in(&field, window, |v, _, e: &TextEditorEvent, _, cx| match e {
            TextEditorEvent::Changed => cx.notify(),
            TextEditorEvent::Submit => {
                if v.matches(cx) {
                    cx.emit(DeleteConfirmEvent::Confirm);
                }
            }
        });
        Self {
            field,
            delete: stop(cx),
            cancel: stop(cx),
            _subscriptions: vec![sub],
        }
    }

    /// The words typed match.
    #[must_use]
    pub fn matches(&self, cx: &App) -> bool {
        self.field
            .read(cx)
            .editor()
            .plain_text()
            .trim()
            .eq_ignore_ascii_case(CONFIRM_WORDS)
    }
}

impl Render for DeleteConfirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let ready = self.matches(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .pt(px(space::S2))
            .child(form::field(
                "Type \u{201c}delete my account\u{201d}",
                self.field.clone(),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(space::S2))
                    .child(
                        button(
                            "confirm-cancel",
                            "Cancel",
                            ButtonStyle::Secondary,
                            &self.cancel,
                            &theme,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DeleteConfirmEvent::Cancel))),
                    )
                    .child(
                        button(
                            "confirm-delete",
                            "Delete my account",
                            ButtonStyle::Danger,
                            &self.delete,
                            &theme,
                        )
                        .disabled(!ready)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DeleteConfirmEvent::Confirm))),
                    ),
            )
    }
}
