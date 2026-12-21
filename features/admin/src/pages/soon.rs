//! The pages whose server parts aren't built yet (Retention, Legal holds, eDiscovery export,
//! Integrations, Agents): each says what it will do, with the "Coming soon" tag, in its place
//! (never hidden).

use gpui::{Context, Render, Window};
use kizuna_client_view::admin::Page;
use kizuna_session::rendered;
use kizuna_ui_kit::badge::coming_soon;
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::secondary;

use super::body;
use crate::names::SOON_VIEW;

/// A page not built yet.
pub(crate) struct SoonPage {
    page: Page,
}

impl SoonPage {
    pub(crate) const fn new(page: Page) -> Self {
        Self { page }
    }
}

impl Render for SoonPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SOON_VIEW, cx);
        let space = cx.theme().space;
        let says = self.page.soon().unwrap_or_default();
        div().id("admin-soon").size_full().child(
            body(self.page).child(
                // The sentence wraps in a narrow pane; the tag keeps its size after it (or
                // under it, when there is no room beside).
                panel().child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space.s2)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(secondary(says).readable("admin-soon-says")),
                        )
                        .child(div().flex_none().child(coming_soon("admin-soon-tag"))),
                ),
            ),
        )
    }
}
