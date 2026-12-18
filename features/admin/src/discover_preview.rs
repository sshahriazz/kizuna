//! Discover's preview of a community, in place of the cards: Back (Esc), its name, members
//! and tags, description, channels and whether newcomers agree to the rules first, then Join
//! (or Open once joined). A preview that didn't load, or a join that failed, says so in place
//! with Try again.

use kizuna_client_view::admin::Loading;
use kizuna_client_view::admin::discover::Preview;
use kizuna_client_view::admin::words as w;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::heading::{page_title, section};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::{SkeletonShape, inline_error, skeleton};
use kizuna_ui_kit::text::{muted, secondary};

use crate::discover::DiscoverScreen;

impl DiscoverScreen {
    pub(crate) fn preview(&self, preview: &Preview, cx: &mut gpui::Context<Self>) -> AnyElement {
        let back = button("discover-back", w::BACK)
            .icon(Icon::ChevronLeft)
            .variant(ButtonStyle::Ghost)
            .focusable(&self.back)
            .on_click(cx.listener(|s, _, window, cx| s.close_preview(window, cx)));
        let name = preview
            .card
            .as_ref()
            .map_or_else(String::new, |c| c.name.clone());
        let body: AnyElement = match preview.state {
            Loading::Loading => skeleton(
                "discover-preview-loading",
                w::PREVIEW,
                SkeletonShape::Rows(3),
            )
            .into_any_element(),
            Loading::Failed => {
                let id = preview.id;
                inline_error("discover-preview-failed", w::LOADING_FAILED)
                    .focusable(&self.retry_preview)
                    .on_retry(cx.listener(move |s, _, window, cx| s.open_preview(id, window, cx)))
                    .into_any_element()
            }
            Loading::Ready => {
                let p = preview.clone();
                let joined = preview.card.as_ref().is_some_and(|c| c.joined);
                let join = button("discover-join", if joined { w::OPEN } else { w::JOIN })
                    .variant(ButtonStyle::Primary)
                    .focusable(&self.join)
                    .disabled(preview.joining)
                    .on_click(cx.listener(move |s, _, _, cx| s.join(&p, cx)));
                let channels: Vec<AnyElement> = preview
                    .channels
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        secondary(c.clone())
                            .readable(("discover-channel", i))
                            .into_any_element()
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s4)
                    .children(preview.card.as_ref().map(|c| {
                        muted(format!("{} · {}", c.members, c.tags))
                            .readable("discover-preview-tags")
                    }))
                    .children(
                        preview
                            .card
                            .as_ref()
                            .filter(|c| !c.description.is_empty())
                            .map(|c| {
                                secondary(c.description.clone()).readable("discover-preview-about")
                            }),
                    )
                    .child(
                        section("discover-preview-channels", w::CHANNELS_IN_IT)
                            .child(panel().rows().children(channels)),
                    )
                    .children(
                        (!preview.screening.is_empty()).then(|| {
                            muted(preview.screening).readable("discover-preview-screening")
                        }),
                    )
                    .child(div().flex().child(join))
                    .children(self.join_failed.clone().map(|why| {
                        let p = preview.clone();
                        inline_error("discover-join-failed", why)
                            .focusable(&self.retry_join)
                            .on_retry(cx.listener(move |s, _, _, cx| s.join(&p, cx)))
                    }))
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(cx.theme().space.s4)
            .child(div().flex().child(back))
            .child(page_title("discover-preview-title", name).level(2))
            .child(body)
            .into_any_element()
    }
}
