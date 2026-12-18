//! Rules screening (slice 10.6; the sample's `admin.screening`): whether newcomers agree to the
//! rules before they post (a switch, applied at once), and the rules channel (a select: the
//! channel named #rules, or a channel chosen). Disabled, saying why, without Manage workspace.

use gpui::{Context, Entity, FocusHandle, Render, Subscription, Window};
use kizuna_client_core::backend::{ScreeningChange, WorkspaceId};
use kizuna_client_engine::AccessIntent;
use kizuna_client_view::admin::screening::{ScreeningArgs, ScreeningModel};
use kizuna_client_view::admin::{Loading, Page, words as w};
use kizuna_session::{Feed, Intent, Session, rendered};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, screen_error, skeleton};
use kizuna_ui_kit::text::muted;

use super::{Changes, ask, body};
use crate::names::SCREENING_VIEW;

/// The rules screening page.
pub(crate) struct ScreeningPage {
    session: Entity<Session>,
    feed: Feed<ScreeningModel>,
    changes: Changes,
    switch: FocusHandle,
    channel: FocusHandle,
    retry: FocusHandle,
    _replies: Subscription,
}

fn feed(page: &mut ScreeningPage) -> &mut Feed<ScreeningModel> {
    &mut page.feed
}

impl ScreeningPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if page.changes.heard(event).is_some() {
                cx.notify();
            }
        });
        let page = Self {
            feed: Feed::new(&session, ScreeningArgs { workspace }, feed, cx),
            session,
            changes: Changes::default(),
            switch: cx.focus_handle().tab_stop(true),
            channel: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            _replies: replies,
        };
        page.fetch(cx);
        page
    }

    fn fetch(&self, cx: &mut Context<Self>) {
        let workspace = self.feed.model().workspace;
        for intent in [
            AccessIntent::FetchRulesScreening { workspace },
            AccessIntent::FetchPermissions { workspace },
        ] {
            let _ = ask(&self.session, Intent::Access(intent), cx);
        }
    }

    fn change(&mut self, edit: impl FnOnce(&mut ScreeningChange), cx: &mut Context<Self>) {
        let mut change = ScreeningChange::of(self.feed.model().workspace);
        edit(&mut change);
        let intent = Intent::Access(AccessIntent::UpdateRulesScreening { change });
        self.changes.send(&self.session, intent, cx);
    }
}

impl Render for ScreeningPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SCREENING_VIEW, cx);
        let model = self.feed.model().clone();
        let content = match model.state {
            Loading::Loading => skeleton("screening-loading", w::SCREENING, SkeletonShape::Rows(2))
                .into_any_element(),
            Loading::Failed => screen_error(
                "screening-failed",
                w::LOADING_FAILED,
                model.error.clone().unwrap_or_default(),
            )
            .focusable(&self.retry)
            .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
            .into_any_element(),
            Loading::Ready => {
                let locked = !model.may.yes;
                let me = cx.weak_entity();
                let on = switch("screening-switch", w::SCREENING_SWITCH)
                    .label_shown(false)
                    .toggle_state(model.enabled)
                    .disabled(locked)
                    .focusable(&self.switch)
                    .on_toggle(move |on, _, cx| {
                        let _ = me.update(cx, |p, cx| p.change(|c| c.enabled = Some(on), cx));
                    });
                let me = cx.weak_entity();
                let channels = model.channels.clone();
                let channel = select(
                    "screening-channel",
                    w::RULES_CHANNEL,
                    model
                        .channels
                        .iter()
                        .map(|(_, label)| option(label.clone())),
                )
                .value(Some(model.chosen))
                .disabled(locked)
                .focusable(&self.channel)
                .on_change(move |i, _, cx| {
                    if let Some((id, _)) = channels.get(i).cloned() {
                        let _ = me.update(cx, |p, cx| p.change(|c| c.rules_channel = Some(id), cx));
                    }
                });
                let why = model
                    .may
                    .why
                    .filter(|_| locked)
                    .map(|why| muted(why).readable("screening-why"));
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s2)
                    .children(why)
                    .child(
                        panel()
                            .rows()
                            .child(
                                setting_row("screening-switch-row", w::SCREENING_SWITCH)
                                    .about(w::SCREENING_ABOUT)
                                    .control(on),
                            )
                            .child(
                                setting_row("screening-channel-row", w::RULES_CHANNEL)
                                    .about(w::RULES_CHANNEL_ABOUT)
                                    .control(channel),
                            ),
                    )
                    .into_any_element()
            }
        };
        body(Page::Screening)
            .children(self.changes.error("screening-failed-change"))
            .child(content)
    }
}
