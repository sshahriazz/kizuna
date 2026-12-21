//! The pages with no topic of their own:
//!
//! - **Profile:** coming soon in place (S11 shows your profile; editing it waits for its page).
//! - **Notifications:** S10's settings (desktop notifications, the level everywhere, the do
//!   not disturb schedule), handed in by the host.
//! - **About Kizuna:** the version, the open-source licences (the licences window), and where
//!   places come from: DB-IP Lite's attribution (CC BY 4.0, the owner's choice), linked.

use std::rc::Rc;

use gpui::{AnyView, Context, FocusHandle, Render, Window};
use kizuna_client_view::settings::{Page, words};
use kizuna_session::rendered;
use kizuna_ui_kit::badge::coming_soon;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::form::setting_row;
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{muted, secondary};

use super::body;
use crate::names::PLAIN_VIEW;

/// Opens the licences window (the app's).
pub(crate) type OpenLicences = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a plain page shows.
enum Shows {
    Profile,
    Notifications(AnyView),
    About {
        licences: OpenLicences,
        button: FocusHandle,
        link: FocusHandle,
    },
}

/// A page with no topic of its own.
pub(crate) struct PlainPage {
    shows: Shows,
}

impl PlainPage {
    pub(crate) const fn profile() -> Self {
        Self {
            shows: Shows::Profile,
        }
    }

    pub(crate) const fn notifications(body: AnyView) -> Self {
        Self {
            shows: Shows::Notifications(body),
        }
    }

    pub(crate) fn about(licences: OpenLicences, cx: &mut Context<Self>) -> Self {
        Self {
            shows: Shows::About {
                licences,
                button: cx.focus_handle().tab_stop(true),
                link: cx.focus_handle().tab_stop(true),
            },
        }
    }

    const fn page(&self) -> Page {
        match self.shows {
            Shows::Profile => Page::Profile,
            Shows::Notifications(_) => Page::Notifications,
            Shows::About { .. } => Page::About,
        }
    }
}

impl Render for PlainPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PLAIN_VIEW, cx);
        let gap = cx.theme().space.s2;
        let content = match &self.shows {
            // The line wraps in a narrow pane rather than running past it.
            Shows::Profile => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(gap)
                .child(div().flex_none().child(coming_soon("profile-soon")))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(muted(words::PROFILE_SOON).readable("profile-soon")),
                )
                .into_any_element(),
            // Its own sections: "How you're notified", "Notify me about".
            Shows::Notifications(form) => form.clone().into_any_element(),
            Shows::About {
                licences,
                button: focus,
                link: link_focus,
            } => {
                let open = Rc::clone(licences);
                let version = format!("Kizuna {}", kizuna_build_info::LONG_VERSION);
                let show = button("about-licences", words::SHOW_LICENCES)
                    .variant(ButtonStyle::Secondary)
                    .focusable(focus)
                    .on_click(move |_, window, cx| open(window, cx));
                let db_ip = link("about-db-ip", words::DB_IP_LINK)
                    .external(true)
                    .focusable(link_focus)
                    .on_click(|_, _, cx| cx.open_url(words::DB_IP_URL));
                div()
                    .flex()
                    .flex_col()
                    .gap(cx.theme().space.s8)
                    .child(
                        section("about-build", words::VERSION)
                            .child(secondary(version).readable("about-version")),
                    )
                    .child(
                        section("about-licences-section", words::LICENCES).child(
                            panel().rows().child(
                                setting_row("about-licences-row", words::LICENCES)
                                    .about(words::LICENCES_ABOUT)
                                    .control(show),
                            ),
                        ),
                    )
                    .child(
                        section("about-places", words::PLACES)
                            .child(secondary(words::PLACES_ABOUT).readable("about-places"))
                            .child(div().child(db_ip)),
                    )
                    .into_any_element()
            }
        };
        div()
            .id("settings-plain")
            .size_full()
            .child(body(self.page()).child(content))
    }
}
