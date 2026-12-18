//! Security activity (slices 3.5 and 3.7; the sample's page): the last 90 days of what happened
//! to the account, newest first, as tall rows (what, when, which device, the city), "This
//! wasn't me" at each row's end; a filter (a select) shows one kind; "Show older activity"
//! loads the next page. "This wasn't me" opens what to do (an alert dialog, "Got it"): the
//! steps are the person's to take, nothing is sent.
//!
//! The log is fetched as the page opens and forgotten as it closes (`CloseAuditLog`), so a
//! workspace's audit log never shows here and this one never shows there.

use gpui::{Context, Entity, FocusHandle, Render, Task, Window};
use kizuna_client_core::backend::audit::SecurityKind;
use kizuna_client_engine::ComplianceIntent;
use kizuna_client_view::settings::security::filters;
use kizuna_client_view::settings::{
    Loading, Page, SecurityArgs, SecurityModel, SecurityRow, words,
};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{RowKind, RowRole, list_item};
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::overlay::{Dialog, Kind, Slot, dialog_action};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};

use super::{body, minutes, now};
use crate::names::SECURITY_VIEW;

/// The security activity page.
pub(crate) struct SecurityPage {
    session: Entity<Session>,
    feed: Feed<SecurityModel>,
    root: FocusHandle,
    filter: FocusHandle,
    not_me: Vec<FocusHandle>,
    more: FocusHandle,
    retry: FocusHandle,
    dialog: Slot<Dialog>,
    _minutes: Task<()>,
}

fn feed(page: &mut SecurityPage) -> &mut Feed<SecurityModel> {
    &mut page.feed
}

/// A kind's glyph.
const fn glyph(kind: Option<SecurityKind>) -> Icon {
    match kind {
        Some(SecurityKind::SignIn | SecurityKind::NewDevice) => Icon::DeviceDesktop,
        Some(SecurityKind::FailedSignIn | SecurityKind::MethodChange) => Icon::Shield,
        Some(SecurityKind::EndedSession) => Icon::Lock,
        Some(SecurityKind::DataRequest) => Icon::Download,
        None => Icon::History,
    }
}

impl SecurityPage {
    pub(crate) fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let (now_ms, calendar) = now(cx);
        let feed = Feed::new(&session, SecurityArgs { now_ms, calendar }, feed, cx);
        let root = cx.focus_handle();
        let page = Self {
            dialog: Slot::new(&root),
            root,
            feed,
            filter: cx.focus_handle().tab_stop(true),
            not_me: Vec::new(),
            more: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            session,
            _minutes: minutes(cx, Self::tick),
        };
        page.fetch(None, cx);
        // Closing the page forgets the log.
        cx.on_release(|page, cx| {
            page.session.update(cx, |s, cx| {
                s.handle(Intent::Compliance(ComplianceIntent::CloseAuditLog), cx);
            });
        })
        .detach();
        page
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        self.feed
            .set_args(SecurityArgs { now_ms, calendar }, feed, cx);
    }

    /// The activity of `kind` (none: every kind), from its first page.
    fn fetch(&self, kind: Option<SecurityKind>, cx: &mut Context<Self>) {
        let kinds = kind.into_iter().collect();
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::Compliance(ComplianceIntent::FetchSecurityActivity { kinds }),
                cx,
            );
        });
    }

    fn more(&self, cx: &mut Context<Self>) {
        self.session.update(cx, |s, cx| {
            s.handle(Intent::Compliance(ComplianceIntent::FetchMoreAudit), cx);
        });
    }

    /// "This wasn't me": what happened (`summary`), then what to do.
    fn not_me(&mut self, summary: String, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.open(
            Kind::Dialog,
            |p: &mut Self| &mut p.dialog,
            move |_, cx| {
                let summary = summary.clone();
                Dialog::new(words::NOT_ME_TITLE, cx)
                    .alert()
                    .body(move |_, cx| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(cx.theme().space.s3)
                            .child(a11y::text("not-me-what", summary.clone()))
                            .child(a11y::text("not-me-1", words::NOT_ME_STEP_1))
                            .child(a11y::text("not-me-2", words::NOT_ME_STEP_2))
                            .child(a11y::text("not-me-3", words::NOT_ME_STEP_3))
                            .into_any_element()
                    })
                    .actions(
                        [dialog_action("not-me-done", words::GOT_IT)
                            .variant(ButtonStyle::Primary)
                            .safe()],
                        cx,
                    )
            },
            window,
            cx,
        );
    }

    fn row(&self, index: usize, row: &SecurityRow, cx: &mut Context<Self>) -> AnyElement {
        let mut detail = vec![row.when.clone(), row.device.clone()];
        if !row.place.is_empty() {
            detail.push(row.place.clone());
        }
        let not_me = button(("security-not-me", index), words::NOT_ME)
            .variant(ButtonStyle::Ghost)
            .accessible_name(row.not_me_label.clone())
            .focusable(&self.not_me[index])
            .on_click({
                let summary = row.summary.clone();
                cx.listener(move |p, _, window, cx| p.not_me(summary.clone(), window, cx))
            });
        list_item(("security-row", index), row.what.clone())
            .kind(RowKind::Tall)
            .role(RowRole::Item)
            .icon(glyph(row.kind))
            .detail(detail.join(" · "))
            .accessible_name(row.label.clone())
            .end(not_me)
            .into_any_element()
    }

    fn rows(&mut self, model: &SecurityModel, cx: &mut Context<Self>) -> AnyElement {
        if model.rows.is_empty() {
            return empty_state("security-empty", Icon::Shield, words::NOTHING_LATELY)
                .into_any_element();
        }
        while self.not_me.len() < model.rows.len() {
            self.not_me.push(cx.focus_handle().tab_stop(true));
        }
        let rows: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| self.row(i, row, cx))
            .collect();
        let more = model.more.then(|| {
            div().child(
                button("security-more", words::SHOW_MORE)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.more)
                    .on_click(cx.listener(|p, _, _, cx| p.more(cx))),
            )
        });
        let more_failed = model.error.is_some().then(|| {
            inline_error("security-more-failed", words::ACTIVITY_MORE_FAILED)
                .focusable(&self.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.more(cx)))
        });
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .child(
                panel().child(
                    div()
                        .id("security-list")
                        .role(Role::List)
                        .aria_label(SharedString::new_static(words::ACTIVITY_LIST))
                        .flex()
                        .flex_col()
                        .children(rows),
                ),
            )
            .children(more_failed)
            .children(more)
            .into_any_element()
    }
}

impl Render for SecurityPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SECURITY_VIEW, cx);
        let model = self.feed.model().clone();
        let choices = filters();
        let chosen = choices.iter().position(|(k, _)| *k == model.filter);
        let kinds: Vec<Option<SecurityKind>> = choices.iter().map(|(k, _)| *k).collect();
        let me = cx.weak_entity();
        let filter = select(
            "security-filter",
            words::SHOW,
            choices.iter().map(|(_, label)| option(*label)),
        )
        .value(chosen)
        .focusable(&self.filter)
        .on_change(move |i, _, cx| {
            if let Some(kind) = kinds.get(i).copied() {
                let _ = me.update(cx, |p, cx| p.fetch(kind, cx));
            }
        });
        let content = match model.state {
            Loading::Loading => skeleton(
                "security-loading",
                words::ACTIVITY_LOADING,
                SkeletonShape::Rows(4),
            )
            .into_any_element(),
            Loading::Failed => screen_error(
                "security-failed",
                words::ACTIVITY_FAILED,
                words::SESSIONS_FAILED_SENTENCE,
            )
            .focusable(&self.retry)
            .on_retry(cx.listener(|p, _, _, cx| p.fetch(p.feed.model().filter, cx)))
            .into_any_element(),
            Loading::Ready => self.rows(&model, cx),
        };
        div()
            .id("settings-security")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Security)
                    .child(setting_row("security-show", words::SHOW).control(filter))
                    .child(content),
            )
            .children(self.dialog.render())
    }
}
