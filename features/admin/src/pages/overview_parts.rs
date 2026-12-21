//! Overview's parts: the numbers (stat tiles, a skeleton bar in each while they load, so the
//! tiles keep their height), members by role (a chart; its skeleton has the chart's rows), the
//! activity over time (coming soon, its sentence wrapping), the details (name, a description
//! over several lines, the icon, the default channel) and Save with what it said.

use gpui::Context;
use kizuna_client_view::admin::overview::OverviewModel;
use kizuna_client_view::admin::overview_draft::OverviewDraft;
use kizuna_client_view::admin::{Loading, words as w};
use kizuna_ui_kit::badge::coming_soon;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::chart::{ChartBar, bar_chart, stat_tile};
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::menu::{option, select};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, live_line, skeleton};
use kizuna_ui_kit::text::secondary;
use kizuna_ui_kit::theme::Tone;

use super::lock;
use super::overview::{OverviewPage, SAVE_PLACE};

impl OverviewPage {
    pub(super) fn numbers(&self, model: &OverviewModel, cx: &mut Context<Self>) -> AnyElement {
        let space = cx.theme().space;
        let loading = model.stats == Loading::Loading;
        let tiles = div()
            .flex()
            .gap(space.s3)
            .children(model.tiles.iter().enumerate().map(|(i, t)| {
                stat_tile(("overview-tile", i), t.label, t.value.clone()).loading(loading)
            }));
        let failed = (model.stats == Loading::Failed).then(|| {
            inline_error("overview-numbers-failed", w::LOADING_FAILED)
                .focusable(&self.focus.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
        });
        section("overview-numbers", w::NUMBERS)
            .child(tiles)
            .children(failed)
            .into_any_element()
    }

    pub(super) fn chart(&self, model: &OverviewModel) -> AnyElement {
        let content = match model.chart {
            Loading::Loading => skeleton(
                "overview-chart-loading",
                w::MEMBERS_BY_ROLE,
                SkeletonShape::Chart(self.chart_rows),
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

    /// Activity over time: coming soon (the server counts messages this week only). The
    /// sentence takes the line and wraps; the tag keeps its width.
    pub(super) fn activity(&self, cx: &mut Context<Self>) -> AnyElement {
        section("overview-activity", w::ACTIVITY)
            .child(
                panel().child(
                    div()
                        .flex()
                        .items_start()
                        .gap(cx.theme().space.s2)
                        .child(
                            div().flex_1().min_w_0().child(
                                secondary(w::ACTIVITY_SOON).readable("overview-activity-says"),
                            ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .child(coming_soon("overview-activity-soon")),
                        ),
                ),
            )
            .into_any_element()
    }

    pub(super) fn details(
        &mut self,
        model: &OverviewModel,
        draft: &OverviewDraft,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let locked = !model.may_edit.yes;
        let name_locked = lock(&self.name, locked, cx);
        let description_locked = lock(&self.description, locked, cx);
        let me = cx.weak_entity();
        let chosen = self.chosen.channel.or(model.default_channel);
        let channel = select(
            "overview-default-channel",
            w::DEFAULT_CHANNEL,
            model.channels.iter().map(|c| option(c.label.clone())),
        )
        .value(chosen)
        .focusable(&self.focus.default_channel)
        .on_change(move |i, _, cx| {
            let _ = me.update(cx, |p, cx| {
                p.chosen.channel = Some(i);
                p.edited(cx);
            });
        });
        let icon = self.icon(model, draft, cx);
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
                    .child(icon)
                    .child(
                        setting_row("overview-default", w::DEFAULT_CHANNEL)
                            .about(w::DEFAULT_CHANNEL_ABOUT)
                            .control(channel.disabled(locked)),
                    ),
            )
            .into_any_element()
    }

    /// Save, busy while it goes, disabled with nothing to save, and what it said beside it:
    /// "Changes saved." (a live line), or why it failed.
    pub(super) fn save_row(
        &self,
        model: &OverviewModel,
        draft: &OverviewDraft,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let locked = !model.may_edit.yes;
        let dirty = draft.dirty(model);
        let save = button("overview-save", w::SAVE)
            .variant(ButtonStyle::Primary)
            .focusable(&self.focus.save)
            .loading(self.saving.is_some())
            .disabled(locked || !dirty)
            .on_click(cx.listener(|p, _, window, cx| p.save(window, cx)));
        let save = match (locked, dirty) {
            (true, _) => save.reason(model.may_edit.why.unwrap_or(w::NOT_ALLOWED)),
            (false, false) => save.reason(w::NOTHING_TO_SAVE),
            (false, true) => save,
        };
        let saved = (self.just_saved && !dirty)
            .then(|| live_line("overview-saved", Tone::Success, w::CHANGES_SAVED));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(cx.theme().space.s3)
            .child(save)
            .children(saved)
            .children(self.changes.error_at(SAVE_PLACE, "overview-save-failed"))
            .into_any_element()
    }
}
