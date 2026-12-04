//! "Update Kizuna" (slice 2.2, ADR 035): what the main window shows when
//! the server says this build is too old (`Control.UpdateRequired` in answer
//! to `Hello`).
//!
//! It replaces everything in the window (the launch screen, onboarding or
//! the shell): an app the server no longer accepts can't do anything useful,
//! and saying so plainly beats a connection that fails for no visible
//! reason. Two ways on: get the update (the release page, in the browser)
//! or quit. What this device saved stays for the new version.
//!
//! The check runs once at start, against the server this build talks to
//! ([`crate::open_main`]); no server, or one that accepts the app, shows
//! nothing.

use gpui::{
    App, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kizuna_client_core::gateway::Handshake;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::{self, Place, ScreenInfo};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme as _, FocusNext, FocusPrev, a11y, heading, text, toolbar, typography,
};

/// The update screen, in the inventory (Developer → Go to a screen shows it
/// with a made-up minimum version).
pub const SCREENS: [ScreenInfo; 1] = [ScreenInfo {
    id: "app.update",
    name: "Update required",
    area: "Onboarding",
    place: Place::Window,
    covers: &[
        "Update required",
        "Update required › get the update",
        "Update required › quit",
    ],
    path: "When the server needs a newer app (Developer → Go to a screen)",
}];

/// What the screen says. Pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    /// This build's version.
    pub current: String,
    /// The oldest version the server accepts.
    pub required: String,
    /// Where the update is.
    pub release_url: String,
}

impl UpdateNotice {
    /// The notice, if the server asked this build to update.
    #[must_use]
    pub fn from_handshake(handshake: &Handshake) -> Option<Self> {
        match handshake {
            Handshake::UpdateRequired {
                min_client_version,
                release_url,
            } => Some(Self::required(min_client_version, release_url)),
            _ => None,
        }
    }

    /// This build needs `min_client_version` or later (from the live
    /// connection's `Control.UpdateRequired`, slice 2.3).
    #[must_use]
    pub fn required(min_client_version: &str, release_url: &str) -> Self {
        Self {
            current: kizuna_build_info::RELEASE.to_owned(),
            required: min_client_version.to_owned(),
            release_url: release_url.to_owned(),
        }
    }

    /// A notice for the next minor version (Go to a screen, snapshots).
    #[must_use]
    pub fn sample() -> Self {
        let mut parts = kizuna_build_info::VERSION
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0));
        let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        Self {
            current: kizuna_build_info::VERSION.to_owned(),
            required: format!("{major}.{}.0", minor + 1),
            release_url: "https://github.com/sshahriazz/kizuna/releases".to_owned(),
        }
    }

    #[must_use]
    pub fn title(&self) -> String {
        format!("Update to {}", self.required)
    }

    #[must_use]
    pub fn body(&self) -> String {
        format!(
            "This version of Kizuna ({}) is older than the server accepts. Update to keep \
             going; what's saved on this device stays.",
            self.current
        )
    }
}

pub struct UpdateScreen {
    notice: UpdateNotice,
    root: FocusHandle,
    get_button: FocusHandle,
    quit_button: FocusHandle,
}

impl UpdateScreen {
    #[must_use]
    pub fn new(notice: UpdateNotice, cx: &mut Context<Self>) -> Self {
        Self {
            notice,
            root: cx.focus_handle(),
            get_button: cx.focus_handle().tab_stop(true),
            quit_button: cx.focus_handle().tab_stop(true),
        }
    }

    #[must_use]
    pub fn notice(&self) -> &UpdateNotice {
        &self.notice
    }

    /// Where keys start: "Get the update".
    #[must_use]
    pub fn first_focus(&self) -> &FocusHandle {
        &self.get_button
    }
}

impl Focusable for UpdateScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for UpdateScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let app_name = kizuna_build_info::app_name();
        let url = self.notice.release_url.clone();
        div()
            .id("update")
            .key_context("Update")
            .track_focus(&self.root)
            .debug_selector(|| "update".into())
            .role(Role::Main)
            .aria_label(app_name)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(px(space::S6))
            .bg(c.bg_app)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .child(screen::marker("app.update", cx))
            .child(a11y::live_region(
                "update-live",
                format!("Update required. {}", self.notice.title()),
                false,
            ))
            .child(
                div()
                    .id("update-panel")
                    .role(Role::Group)
                    .aria_label("Update Kizuna")
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S3))
                    .max_w(px(420.0))
                    .child(heading::title(
                        "update-title",
                        "Update Kizuna",
                        1,
                        &typography::TITLE_2,
                        &theme,
                    ))
                    .child(text::strong(self.notice.title(), &theme).id("update-version"))
                    .child(
                        text::readable("update-body", self.notice.body(), text::secondary, &theme)
                            .text_center(),
                    )
                    .child(
                        toolbar::actions()
                            .justify_center()
                            .mt(px(space::S2))
                            .child(
                                button(
                                    "update-get",
                                    "Get the update",
                                    ButtonStyle::Primary,
                                    &self.get_button,
                                    &theme,
                                )
                                .leading_icon(Icon::Download)
                                .spoken("Get the update, opens the release page in your browser")
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                            )
                            .child(
                                button(
                                    "update-quit",
                                    "Quit",
                                    ButtonStyle::Secondary,
                                    &self.quit_button,
                                    &theme,
                                )
                                .on_click(|_, _, cx| cx.quit()),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_update_required_makes_a_notice() {
        let notice = UpdateNotice::from_handshake(&Handshake::UpdateRequired {
            min_client_version: "0.4.0".into(),
            release_url: "https://example.com/r".into(),
        })
        .unwrap();
        assert_eq!(notice.required, "0.4.0");
        assert_eq!(notice.current, kizuna_build_info::RELEASE);
        assert_eq!(notice.title(), "Update to 0.4.0");
        assert!(notice.body().contains(kizuna_build_info::RELEASE));
        for other in [
            Handshake::Failed("refused".into()),
            Handshake::Refused("x".into()),
            Handshake::TryLater { after_ms: 1 },
        ] {
            assert_eq!(UpdateNotice::from_handshake(&other), None);
        }
    }

    #[test]
    fn the_sample_asks_for_the_next_minor_version() {
        let sample = UpdateNotice::sample();
        let mut parts = kizuna_build_info::VERSION.split('.');
        let major = parts.next().unwrap();
        let minor: u64 = parts.next().unwrap().parse().unwrap();
        assert_eq!(sample.required, format!("{major}.{}.0", minor + 1));
    }
}
