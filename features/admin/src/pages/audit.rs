//! The audit log (slice 10.5; the sample's `admin.audit-log`): filtered by actor and action
//! (selects, asked again at once), "N entries", then the entries, newest first, one Tab stop
//! (↑ ↓ between them); Enter or a click opens one to the fields it changed and the reason.
//! Load more; new entries arrive live. Export writes the log for the filters chosen to a CSV
//! file (`audit_export`). Without View audit log it says so in place. The engine's log closes
//! when the page goes.

use gpui::{AppContext as _, Context, Entity, FocusHandle, Render, Subscription, Task, Window};
use kizuna_client_core::backend::audit::WorkspaceLogFilter;
use kizuna_client_core::backend::{AuditEntryId, WorkspaceId};
use kizuna_client_engine::ComplianceIntent;
use kizuna_client_view::admin::audit::{AuditArgs, AuditModel, AuditRow};
use kizuna_client_view::admin::{Loading, Page, words as w};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::expandable::expandable_row;
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{
    SkeletonShape, empty_state, inline_error, permission_denied, screen_error, skeleton,
};
use kizuna_ui_kit::text::{muted, secondary};

use super::audit_export::Export;
use super::{ask, body, minutes, now};
use crate::names::AUDIT_VIEW;

/// The audit log page.
pub(crate) struct AuditPage {
    pub(super) session: Entity<Session>,
    feed: Feed<AuditModel>,
    rows: Entity<RovingList>,
    actor: FocusHandle,
    action: FocusHandle,
    more: FocusHandle,
    retry: FocusHandle,
    pub(super) export: Export,
    pub(super) export_focus: FocusHandle,
    pub(super) export_retry: FocusHandle,
    _closed: Subscription,
    _replies: Subscription,
    _minutes: Task<()>,
}

fn feed(page: &mut AuditPage) -> &mut Feed<AuditModel> {
    &mut page.feed
}

impl AuditPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (now_ms, calendar) = now(cx);
        let args = AuditArgs {
            workspace,
            actor: None,
            action: None,
            open: None,
            calendar,
            now_ms,
        };
        // One log at a time in the engine: this one closes with the page.
        let closed = cx.on_release(|page: &mut Self, cx| {
            page.export_left(cx);
            page.session.update(cx, |s, cx| {
                s.handle(Intent::Compliance(ComplianceIntent::CloseAuditLog), cx);
            });
        });
        let replies = cx.subscribe_in(&session, window, |page: &mut Self, _, event, window, cx| {
            page.export_heard(event, window, cx);
        });
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            rows: cx.new(|cx| RovingList::new(Vec::new(), false, cx)),
            actor: stop(cx),
            action: stop(cx),
            more: stop(cx),
            retry: stop(cx),
            export: Export::Idle,
            export_focus: stop(cx),
            export_retry: stop(cx),
            _closed: closed,
            _replies: replies,
            _minutes: minutes(cx, Self::tick),
        };
        let workspace_permissions =
            kizuna_client_engine::AccessIntent::FetchPermissions { workspace };
        let _ = ask(&page.session, Intent::Access(workspace_permissions), cx);
        page.fetch(cx);
        page
    }

    pub(super) fn workspace(&self) -> WorkspaceId {
        self.feed.memo().args().workspace
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let (now_ms, calendar) = now(cx);
        self.set_args(|a| (a.now_ms, a.calendar) = (now_ms, calendar), cx);
    }

    fn set_args(&mut self, change: impl FnOnce(&mut AuditArgs), cx: &mut Context<Self>) {
        let mut args = self.feed.memo().args().clone();
        change(&mut args);
        self.feed.set_args(args, feed, cx);
        cx.notify();
    }

    /// The filters as they are.
    pub(super) fn filter(&self) -> WorkspaceLogFilter {
        let args = self.feed.memo().args();
        let mut filter = WorkspaceLogFilter::all(args.workspace);
        filter.actor = args.actor;
        filter.actions = args.action.map(str::to_owned).into_iter().collect();
        filter
    }

    /// The log, asked for again with the filters as they are.
    fn fetch(&self, cx: &mut Context<Self>) {
        let filter = self.filter();
        let intent = Intent::Compliance(ComplianceIntent::FetchAuditLog { filter });
        let _ = ask(&self.session, intent, cx);
    }

    fn more(&self, cx: &mut Context<Self>) {
        let _ = ask(
            &self.session,
            Intent::Compliance(ComplianceIntent::FetchMoreAudit),
            cx,
        );
    }

    fn filter_actor(&mut self, index: usize, cx: &mut Context<Self>) {
        let actor = self.feed.model().actors.get(index).and_then(|c| c.value);
        self.set_args(|a| (a.actor, a.open) = (actor, None), cx);
        self.fetch(cx);
    }

    fn filter_action(&mut self, index: usize, cx: &mut Context<Self>) {
        let action = self.feed.model().actions.get(index).and_then(|c| c.value);
        self.set_args(|a| (a.action, a.open) = (action, None), cx);
        self.fetch(cx);
    }

    fn toggle(&mut self, id: AuditEntryId, cx: &mut Context<Self>) {
        self.set_args(
            |a| a.open = if a.open == Some(id) { None } else { Some(id) },
            cx,
        );
    }

    fn filters(&self, model: &AuditModel, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.weak_entity();
        let actors = select(
            "audit-actor",
            w::ACTOR,
            model.actors.iter().map(|c| option(c.label.clone())),
        )
        .value(Some(model.actor))
        .focusable(&self.actor)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| p.filter_actor(i, cx));
        });
        let me = cx.weak_entity();
        let actions = select(
            "audit-action",
            w::ACTION,
            model.actions.iter().map(|c| option(c.label.clone())),
        )
        .value(Some(model.action))
        .focusable(&self.action)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| p.filter_action(i, cx));
        });
        let export = self.export_button(model.state == Loading::Ready, cx);
        let status = self.export_status(cx);
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s2)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(cx.theme().space.s2)
                    .child(actors)
                    .child(actions)
                    .child(export),
            )
            .children(status)
            .into_any_element()
    }

    fn entry(&self, i: usize, row: &AuditRow, cx: &mut Context<Self>) -> AnyElement {
        let id = row.id;
        let details: Vec<AnyElement> = row
            .changes
            .iter()
            .enumerate()
            .map(|(n, c)| {
                // Read and seen alike: "Name changed from Mods to Moderators".
                secondary(c.a11y_label.clone())
                    .readable(("audit-change", i * 100 + n))
                    .into_any_element()
            })
            .chain((!row.reason.is_empty()).then(|| {
                muted(row.reason.clone())
                    .readable(("audit-reason", i))
                    .into_any_element()
            }))
            .collect();
        expandable_row(
            ("audit-entry", i),
            format!("{} {} {}", row.actor, row.action, row.target),
        )
        .detail(row.when.clone())
        .expanded(row.open)
        .focusable(&self.rows.read(cx).handle(i))
        .on_click(cx.listener(move |p, _, _, cx| p.toggle(id, cx)))
        .children(details)
        .into_any_element()
    }

    fn entries(
        &mut self,
        model: &AuditModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if model.rows.is_empty() {
            return empty_state("audit-none", Icon::History, w::NOTHING_LOGGED).into_any_element();
        }
        let labels: Vec<SharedString> = model
            .rows
            .iter()
            .map(|r| r.a11y_label.clone().into())
            .collect();
        self.rows.update(cx, |rows, cx| {
            if rows.labels() != labels.as_slice() {
                rows.set_labels(labels, cx);
            }
            rows.sync(window);
        });
        let items: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| self.entry(i, row, cx))
            .collect();
        keyed_keys(
            div()
                .id("audit-entries")
                .role(Role::List)
                .aria_label(SharedString::new_static(w::AUDIT_LOG))
                .flex()
                .flex_col()
                .children(items),
            Axis::Vertical,
            &self.rows,
        )
        .into_any_element()
    }
}

impl Render for AuditPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(AUDIT_VIEW, cx);
        let model = self.feed.model().clone();
        let content: Vec<AnyElement> = if !model.may.yes {
            vec![
                permission_denied(
                    "audit-denied",
                    w::AUDIT_LOG,
                    model.may.why.unwrap_or(w::NOT_ALLOWED),
                )
                .into_any_element(),
            ]
        } else {
            let filters = self.filters(&model, cx);
            let list = match model.state {
                Loading::Loading => skeleton("audit-loading", w::AUDIT_LOG, SkeletonShape::Rows(5))
                    .into_any_element(),
                Loading::Failed => screen_error(
                    "audit-failed",
                    w::LOADING_FAILED,
                    model.error.clone().unwrap_or_default(),
                )
                .focusable(&self.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
                Loading::Ready => {
                    let entries = self.entries(&model, window, cx);
                    let more = model.more.then(|| {
                        button("audit-more", w::LOAD_MORE)
                            .variant(ButtonStyle::Secondary)
                            .focusable(&self.more)
                            .disabled(model.fetching)
                            .on_click(cx.listener(|p, _, _, cx| p.more(cx)))
                    });
                    let failed_more =
                        model
                            .error
                            .clone()
                            .filter(|_| !model.rows.is_empty())
                            .map(|why| {
                                inline_error("audit-more-failed", why)
                                    .focusable(&self.retry)
                                    .on_retry(cx.listener(|p, _, _, cx| p.more(cx)))
                            });
                    div()
                        .flex()
                        .flex_col()
                        .gap(cx.theme().space.s2)
                        .child(muted(model.count.clone()).readable("audit-count"))
                        .child(panel().child(entries))
                        .children(failed_more)
                        .children(more.map(|m| div().flex().child(m)))
                        .into_any_element()
                }
            };
            vec![filters, list]
        };
        body(Page::AuditLog).children(content)
    }
}
