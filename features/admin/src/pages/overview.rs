//! Overview (slice 4.6; the sample's `admin.overview`; docs/04 §9.8 *Stat tile and chart*):
//! the workspace's numbers as stat tiles, members by role as a bar chart (heard as a table of
//! the same numbers), the activity over time (coming soon), then its details: name,
//! description and default channel, saved together (disabled, saying why, without Manage
//! workspace); the icon colour and the owner, with handing the workspace over coming soon.

use gpui::{AppContext as _, Context, Entity, Render, Subscription, Window};
use kizuna_client_core::backend::{WorkspaceChange, WorkspaceStats};
use kizuna_client_engine::{AccessIntent, DirectoryIntent, MessagingIntent};
use kizuna_client_view::admin::overview::{OverviewArgs, OverviewModel};
use kizuna_client_view::admin::{Answer, Loading, Page, words as w};
use kizuna_session::{
    Feed, Intent, MessagingReply, Outcome, Reply, Session, SessionEvent, WorkspaceId, rendered,
};
use kizuna_ui_kit::badge::coming_soon;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::chart::{ChartBar, bar_chart, stat_tile};
use kizuna_ui_kit::form::{TextField, setting_row};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::secondary;

use super::{Changes, ask, body, fill, lock, typed};
use crate::names::OVERVIEW_VIEW;

/// The overview page.
pub(crate) struct OverviewPage {
    session: Entity<Session>,
    feed: Feed<OverviewModel>,
    stats: Option<kizuna_session::CommandId>,
    name: Entity<TextField>,
    description: Entity<TextField>,
    /// The default channel chosen, not saved yet.
    chosen: Option<usize>,
    /// The fields hold what the workspace said last (filled once it is known).
    filled: bool,
    changes: Changes,
    root: gpui::FocusHandle,
    default_channel: gpui::FocusHandle,
    save: gpui::FocusHandle,
    retry: gpui::FocusHandle,
    _replies: Subscription,
}

fn feed(page: &mut OverviewPage) -> &mut Feed<OverviewModel> {
    &mut page.feed
}

impl OverviewPage {
    pub(crate) fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = OverviewArgs {
            workspace,
            stats: Answer::Waiting,
        };
        let replies = cx.subscribe(&session, |page: &mut Self, _, event, cx| {
            if page.changes.heard(event).is_some() {
                cx.notify();
            }
            if let SessionEvent::Reply(id, result) = event
                && page.stats == Some(*id)
            {
                page.stats = None;
                let stats = match result {
                    Ok(Reply::Messaging(MessagingReply::WorkspaceStats(s))) => Answer::Got(*s),
                    _ => Answer::<WorkspaceStats>::Failed,
                };
                page.set_stats(stats, cx);
            }
        });
        let mut page = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            stats: None,
            name: cx.new(|cx| TextField::single_line(w::NAME, cx)),
            description: cx.new(|cx| TextField::single_line(w::DESCRIPTION, cx)),
            chosen: None,
            filled: false,
            changes: Changes::default(),
            root: cx.focus_handle(),
            default_channel: cx.focus_handle().tab_stop(true),
            save: cx.focus_handle().tab_stop(true),
            retry: cx.focus_handle().tab_stop(true),
            _replies: replies,
        };
        page.fetch(cx);
        page
    }

    fn workspace(&self) -> WorkspaceId {
        self.feed.model().workspace
    }

    /// The numbers and the roles' counts.
    fn fetch(&mut self, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        self.set_stats(Answer::Waiting, cx);
        let intent = Intent::Messaging(MessagingIntent::FetchWorkspaceStats { workspace });
        self.stats = match ask(&self.session, intent, cx) {
            Outcome::Sent(id) => Some(id),
            _ => None,
        };
        if self.stats.is_none() {
            self.set_stats(Answer::Failed, cx);
        }
        let _ = ask(
            &self.session,
            Intent::Access(AccessIntent::FetchRoles { workspace }),
            cx,
        );
    }

    fn set_stats(&mut self, stats: Answer<WorkspaceStats>, cx: &mut Context<Self>) {
        let workspace = self.workspace();
        self.feed
            .set_args(OverviewArgs { workspace, stats }, feed, cx);
    }

    /// The name, description and default channel, saved together.
    fn save(&mut self, cx: &mut Context<Self>) {
        let model = self.feed.model().clone();
        let mut change = WorkspaceChange::of(model.workspace);
        let name = typed(&self.name, cx);
        if name.trim() != model.name {
            change.name = Some(name.trim().to_owned());
        }
        let description = typed(&self.description, cx);
        if description.trim() != model.description {
            change.description = Some(description.trim().to_owned());
        }
        if let Some(i) = self.chosen.filter(|i| Some(*i) != model.default_channel) {
            change.default_channel = model.channels.get(i).map(|c| c.id);
        }
        if change == WorkspaceChange::of(model.workspace) {
            return;
        }
        let intent = Intent::Directory(DirectoryIntent::UpdateWorkspace { change });
        self.changes.send(&self.session, intent, cx);
    }

    fn numbers(&self, model: &OverviewModel, cx: &mut Context<Self>) -> AnyElement {
        let space = cx.theme().space;
        let tiles = div().flex().gap(space.s3).children(
            model
                .tiles
                .iter()
                .enumerate()
                .map(|(i, t)| stat_tile(("overview-tile", i), t.label, t.value.clone())),
        );
        let failed = (model.stats == Loading::Failed).then(|| {
            inline_error("overview-numbers-failed", w::LOADING_FAILED)
                .focusable(&self.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
        });
        section("overview-numbers", w::NUMBERS)
            .child(tiles)
            .children(failed)
            .into_any_element()
    }

    fn chart(&self, model: &OverviewModel) -> AnyElement {
        let content = match model.chart {
            Loading::Loading => skeleton(
                "overview-chart-loading",
                w::MEMBERS_BY_ROLE,
                SkeletonShape::Rows(3),
            )
            .into_any_element(),
            Loading::Failed => {
                inline_error("overview-chart-failed", w::LOADING_FAILED).into_any_element()
            }
            Loading::Ready => bar_chart(
                "overview-chart",
                w::MEMBERS_BY_ROLE,
                (w::COLUMN_ROLE, w::COLUMN_MEMBERS),
                model
                    .members_by_role
                    .iter()
                    .map(|b| ChartBar::new(b.label.clone(), b.value.into(), b.value_text.clone()))
                    .collect(),
            )
            .into_any_element(),
        };
        section("overview-by-role", w::MEMBERS_BY_ROLE)
            .about(w::MEMBERS_BY_ROLE_ABOUT)
            .child(panel().child(content))
            .into_any_element()
    }

    fn details(&mut self, model: &OverviewModel, cx: &mut Context<Self>) -> AnyElement {
        let locked = !model.may_edit.yes;
        let why = model.may_edit.why.unwrap_or_default();
        let name_locked = lock(&self.name, locked, cx);
        let description_locked = lock(&self.description, locked, cx);
        let me = cx.weak_entity();
        let channel = select(
            "overview-default-channel",
            w::DEFAULT_CHANNEL,
            model.channels.iter().map(|c| option(c.label.clone())),
        )
        .value(self.chosen.or(model.default_channel))
        .focusable(&self.default_channel)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| {
                p.chosen = Some(i);
                cx.notify();
            });
        })
        .disabled(locked);
        let save = button("overview-save", w::SAVE)
            .variant(ButtonStyle::Primary)
            .focusable(&self.save)
            .disabled(locked)
            .on_click(cx.listener(|p, _, _, cx| p.save(cx)));
        let save = if locked { save.reason(why) } else { save };
        let colour = select(
            "overview-icon-colour",
            w::ICON_COLOUR,
            [option(w::NO_NUMBER)],
        )
        .value(Some(0))
        .disabled(true);
        let transfer = button("overview-transfer", w::TRANSFER)
            .variant(ButtonStyle::Secondary)
            .disabled(true)
            .reason(w::TRANSFER_SOON);
        let about_owner = format!("{} · {}", model.owner, model.kind_line);
        section("overview-details", w::DETAILS)
            .child(
                panel()
                    .rows()
                    .child(
                        setting_row("overview-name", w::NAME)
                            .field(&self.name)
                            .locked(name_locked),
                    )
                    .child(
                        setting_row("overview-description", w::DESCRIPTION)
                            .about(w::DESCRIPTION_ABOUT)
                            .field(&self.description)
                            .locked(description_locked),
                    )
                    .child(
                        setting_row("overview-default", w::DEFAULT_CHANNEL)
                            .about(w::DEFAULT_CHANNEL_ABOUT)
                            .control(channel),
                    )
                    .child(
                        setting_row("overview-colour", w::ICON_COLOUR)
                            .about(w::ICON_COLOUR_SOON)
                            .control(colour),
                    )
                    .child(
                        setting_row("overview-owner", w::OWNER)
                            .about(about_owner)
                            .control(transfer),
                    ),
            )
            .child(div().flex().child(save))
            .into_any_element()
    }
}

impl Render for OverviewPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(OVERVIEW_VIEW, cx);
        let model = self.feed.model().clone();
        if !self.filled && model.known {
            self.filled = true;
            fill(&self.name, &model.name, cx);
            fill(&self.description, &model.description, cx);
        }
        let activity = section("overview-activity", w::ACTIVITY).child(
            panel().child(
                div()
                    .flex()
                    .items_center()
                    .gap(cx.theme().space.s2)
                    .child(secondary(w::ACTIVITY_SOON).readable("overview-activity-says"))
                    .child(coming_soon("overview-activity-soon")),
            ),
        );
        let numbers = self.numbers(&model, cx);
        let chart = self.chart(&model);
        let details = self.details(&model, cx);
        div()
            .id("admin-overview")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Overview)
                    .children(self.changes.error("overview-failed"))
                    .child(numbers)
                    .child(chart)
                    .child(activity)
                    .child(details),
            )
    }
}
