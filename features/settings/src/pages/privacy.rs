//! Privacy (slices 14.1 and 14.2; the sample's page): export my data, consents, delete my
//! account.
//!
//! - **Export my data:** asked for, then prepared by the server ("Preparing your export…"; the
//!   page may be left), then ready for a week: Download asks where to save it (the system's
//!   save panel) and the session streams it there (owner-only until whole). A failed or
//!   expired export says so and can be asked for again.
//! - **Consents:** coming soon (slice 14.7 has no contract yet).
//! - **Delete my account:** refused while they own workspaces others are in, which are named
//!   with what to do first; else the question (typed confirmation, [`crate::pages::
//!   privacy_dialogs`]). Scheduled, the day it happens and Undo until then.

use std::path::PathBuf;

use gpui::{Context, Entity, FocusHandle, Render, Subscription, Task, Window};
use kizuna_client_core::backend::DataRequestId;
use kizuna_client_engine::ComplianceIntent;
use kizuna_client_view::settings::{
    Erasure, Export, Loading, Page, PrivacyArgs, PrivacyModel, privacy::Download, words,
};
use kizuna_session::{BackendError, CommandId, Feed, Intent, Session, SessionEvent, rendered};
use kizuna_ui_kit::badge::coming_soon;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{
    SkeletonShape, callout, inline_error, live_line, progress_bar, skeleton,
};
use kizuna_ui_kit::text::muted;

use super::privacy_dialogs::Erasing;
use super::{body, minutes, now};
use crate::clock::Clock;
use crate::names::PRIVACY_VIEW;

/// The privacy page.
pub(crate) struct PrivacyPage {
    session: Entity<Session>,
    feed: Feed<PrivacyModel>,
    root: FocusHandle,
    export: FocusHandle,
    download: FocusHandle,
    delete: FocusHandle,
    undo: FocusHandle,
    retry: FocusHandle,
    pub(super) dialog: Slot<Dialog>,
    /// The deletion asked for in the dialog, on its way.
    pub(super) erasing: Erasing,
    /// Undo on its way, and the server's words if it refused.
    undoing: Option<CommandId>,
    refused: Option<String>,
    _minutes: Task<()>,
    _replies: Subscription,
}

fn feed(page: &mut PrivacyPage) -> &mut Feed<PrivacyModel> {
    &mut page.feed
}

/// Where the save panel starts: the Downloads folder, else home.
fn downloads() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

impl PrivacyPage {
    pub(crate) fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let (now_ms, calendar) = now(cx);
        let feed = Feed::new(&session, PrivacyArgs { now_ms, calendar }, feed, cx);
        let replies = cx.subscribe(&session, |page: &mut Self, _, event: &SessionEvent, cx| {
            if let SessionEvent::Reply(id, answer) = event {
                page.answered(*id, answer.as_ref().err(), cx);
            }
        });
        let root = cx.focus_handle();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let page = Self {
            dialog: Slot::new(&root),
            root,
            feed,
            export: stop(cx),
            download: stop(cx),
            delete: stop(cx),
            undo: stop(cx),
            retry: stop(cx),
            erasing: Erasing::default(),
            undoing: None,
            refused: None,
            session,
            _minutes: minutes(cx, Self::tick),
            _replies: replies,
        };
        page.intent(ComplianceIntent::FetchDataRequests, cx);
        page
    }

    /// The model as last built.
    pub(super) fn model(&self) -> &PrivacyModel {
        self.feed.model()
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        self.feed
            .set_args(PrivacyArgs { now_ms, calendar }, feed, cx);
    }

    pub(super) fn intent(
        &self,
        intent: ComplianceIntent,
        cx: &mut Context<Self>,
    ) -> kizuna_session::Outcome {
        self.session
            .update(cx, |s, cx| s.handle(Intent::Compliance(intent), cx))
    }

    /// The server answered command `id`.
    fn answered(&mut self, id: CommandId, error: Option<&BackendError>, cx: &mut Context<Self>) {
        if self.undoing == Some(id) {
            self.undoing = None;
            self.refused = error.map(|e| e.message().to_owned());
            cx.notify();
        }
        self.erase_answered(id, error, cx);
    }

    /// Download: the save panel, then the session streams the export into the file chosen.
    fn download(&mut self, request: DataRequestId, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_new_path(&downloads(), Some(words::SAVE_EXPORT_AS));
        cx.spawn(async move |page, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let _ = page.update(cx, |page, cx| {
                let now_ms = Clock::current(cx).now_ms();
                let into = path.to_string_lossy().into_owned();
                page.intent(
                    ComplianceIntent::DownloadExport {
                        request,
                        into,
                        now_ms,
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        let outcome = self.intent(ComplianceIntent::CancelAccountErasure, cx);
        match outcome {
            kizuna_session::Outcome::Sent(id) => self.undoing = Some(id),
            kizuna_session::Outcome::Refused(why) => self.refused = Some(why.message().to_owned()),
            _ => {}
        }
        cx.notify();
    }

    fn export_part(&self, model: &PrivacyModel, cx: &mut Context<Self>) -> AnyElement {
        let ask = |label: &'static str, cx: &mut Context<Self>| {
            button("privacy-export", label)
                .variant(ButtonStyle::Secondary)
                .icon(Icon::Download)
                .focusable(&self.export)
                .on_click(cx.listener(|p, _, _, cx| {
                    p.intent(ComplianceIntent::RequestDataExport, cx);
                }))
        };
        let part = match &model.export {
            Export::None => div().child(ask(words::EXPORT, cx)),
            Export::Preparing => div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s3)
                .child(live_line(
                    "privacy-preparing",
                    Tone::Info,
                    words::EXPORT_PREPARING,
                ))
                .child(div().child(ask(words::EXPORT, cx).loading(true))),
            Export::Again(why) => div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s3)
                .child(callout("privacy-export-again", Tone::Warning, *why))
                .child(div().child(ask(words::EXPORT, cx))),
            Export::Ready {
                id,
                until,
                size,
                download,
            } => {
                let request = *id;
                let downloading = matches!(download, Some(Download::Downloading { .. }));
                let state = download.as_ref().map(|d| match d {
                    // Said once as it starts; the bar and the bytes move without being read
                    // out each time (they are readable).
                    Download::Downloading { permille, said } => div()
                        .flex()
                        .flex_col()
                        .gap(cx.theme().space.s1)
                        .child(live_line(
                            "privacy-download",
                            Tone::Info,
                            words::DOWNLOADING,
                        ))
                        .child(
                            progress_bar(
                                "privacy-download-progress",
                                words::DOWNLOADING,
                                f32::from(*permille) / 1000.0,
                            )
                            .show_value(true),
                        )
                        .child(muted(said.clone()).readable("privacy-download-bytes"))
                        .into_any_element(),
                    Download::Saved(said) => {
                        live_line("privacy-download", Tone::Success, said.clone())
                            .into_any_element()
                    }
                    Download::Failed(why) => {
                        inline_error("privacy-download", *why).into_any_element()
                    }
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s3)
                    .child(
                        muted(format!("Ready to download {until}, {size}."))
                            .readable("privacy-ready"),
                    )
                    .children(state)
                    .child(
                        div().child(
                            button("privacy-download-button", words::DOWNLOAD)
                                .variant(ButtonStyle::Primary)
                                .icon(Icon::Download)
                                .loading(downloading)
                                .focusable(&self.download)
                                .on_click(cx.listener(move |p, _, _, cx| p.download(request, cx))),
                        ),
                    )
            }
        };
        section("privacy-export-section", words::EXPORT)
            .about(words::EXPORT_ABOUT)
            .child(part)
            .into_any_element()
    }

    fn delete_part(&self, model: &PrivacyModel, cx: &mut Context<Self>) -> AnyElement {
        let refused = self
            .refused
            .clone()
            .map(|why| inline_error("privacy-undo-refused", why));
        let part = match (&model.erasure, &model.owner_first) {
            (
                Erasure::Scheduled {
                    words: said,
                    undoable,
                },
                _,
            ) => {
                let undo = button("privacy-undo", words::UNDO)
                    .variant(ButtonStyle::Secondary)
                    .disabled(!undoable)
                    .loading(self.undoing.is_some())
                    .focusable(&self.undo)
                    .on_click(cx.listener(|p, _, _, cx| p.undo(cx)));
                callout("privacy-scheduled", Tone::Warning, said.clone())
                    .action(undo)
                    .into_any_element()
            }
            (Erasure::None, Some(owned)) => div()
                .flex()
                .flex_col()
                .gap(cx.theme().space.s3)
                .child(callout(
                    "privacy-owner-first",
                    Tone::Warning,
                    format!("{owned} {}", words::OWNER_FIRST_ADVICE),
                ))
                .child(
                    div().child(
                        button("privacy-delete", words::DELETE_BUTTON)
                            .variant(ButtonStyle::Danger)
                            .disabled(true)
                            .reason(owned.clone())
                            .focusable(&self.delete),
                    ),
                )
                .into_any_element(),
            (Erasure::None, None) => div()
                .child(
                    button("privacy-delete", words::DELETE_BUTTON)
                        .variant(ButtonStyle::Danger)
                        .focusable(&self.delete)
                        .on_click(cx.listener(|p, _, window, cx| p.ask_erase(window, cx))),
                )
                .into_any_element(),
        };
        section("privacy-delete-section", words::DELETE)
            .about(words::DELETE_ABOUT)
            .child(part)
            .children(refused)
            .into_any_element()
    }
}

impl Render for PrivacyPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PRIVACY_VIEW, cx);
        let model = self.feed.model().clone();
        let consents = section("privacy-consents", words::CONSENTS)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(cx.theme().space.s2)
                    .child(coming_soon("privacy-consents-soon"))
                    .child(muted(words::CONSENTS_SOON).readable("privacy-consents-soon")),
            )
            .into_any_element();
        let parts: Vec<AnyElement> = match model.state {
            Loading::Loading => vec![
                skeleton(
                    "privacy-loading",
                    words::REQUESTS_LOADING,
                    SkeletonShape::Rows(2),
                )
                .into_any_element(),
                consents,
            ],
            Loading::Failed => vec![
                inline_error("privacy-failed", words::REQUESTS_FAILED)
                    .focusable(&self.retry)
                    .on_retry(cx.listener(|p, _, _, cx| {
                        p.intent(ComplianceIntent::FetchDataRequests, cx);
                    }))
                    .into_any_element(),
                consents,
            ],
            Loading::Ready => vec![
                self.export_part(&model, cx),
                consents,
                self.delete_part(&model, cx),
            ],
        };
        div()
            .id("settings-privacy")
            .track_focus(&self.root)
            .size_full()
            .child(body(Page::Privacy).children(parts))
            .children(self.dialog.render())
    }
}
