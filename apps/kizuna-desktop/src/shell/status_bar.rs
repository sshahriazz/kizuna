//! The status bar along the foot of the window: the connection (a pill:
//! connected, connecting, reconnecting, offline), its round trip, and
//! whether every change is synced. Screen readers can read it as one
//! status line.
//!
//! Until the backend reports them (slice 1.11) it follows the screen state
//! the Developer menu picks.

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled,
    div, px,
};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{Theme, TypographyExt, a11y, typography};

/// Height of the bar.
pub const HEIGHT: f32 = 24.0;

/// What the bar says: the pill, the round trip (if connected) and the
/// sync state.
#[must_use]
pub fn parts(state: ScreenState) -> (&'static str, Option<u32>, &'static str) {
    match state {
        ScreenState::Offline => ("Offline", None, "3 changes waiting to send"),
        ScreenState::Reconnecting => ("Reconnecting…", None, "Changes send when back"),
        ScreenState::Loading => ("Connecting…", None, "Syncing"),
        _ => ("Connected", Some(12), "All changes synced"),
    }
}

pub fn status_bar(theme: &Theme, cx: &App) -> impl IntoElement + use<> {
    let c = theme.colors;
    let state = screen::state(cx);
    let (pill, rtt, sync) = parts(state);
    let dot = match state {
        ScreenState::Offline => c.danger,
        ScreenState::Reconnecting | ScreenState::Loading => c.warning,
        _ => c.success,
    };
    let rtt_text = rtt.map(|ms| format!("{ms} ms"));
    let label = match &rtt_text {
        Some(rtt) => format!("{pill}, round trip {rtt}. {sync}."),
        None => format!("{pill}. {sync}."),
    };
    div()
        .id("status-bar")
        .debug_selector(|| "status-bar".into())
        .child(kizuna_ui_kit::screen::marker("shell.status-bar", cx))
        .role(Role::Status)
        .aria_label(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .h(px(HEIGHT))
        .px(px(space::S3))
        .bg(c.bg_sidebar)
        .border_t_1()
        .border_color(c.border_subtle)
        .type_style(&typography::CAPTION)
        .text_color(c.text_secondary)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(space::S2))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S1))
                        .px(px(space::S1_5))
                        .rounded(px(radius::SM))
                        .bg(c.bg_hover)
                        .child(div().size(px(6.0)).rounded_full().bg(dot))
                        .child(a11y::text("connection", pill)),
                )
                .children(rtt_text.map(|rtt| a11y::text("rtt", rtt))),
        )
        .child(a11y::text("sync", sync))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_follows_the_connection() {
        assert_eq!(
            parts(ScreenState::Populated),
            ("Connected", Some(12), "All changes synced")
        );
        assert_eq!(parts(ScreenState::Offline).1, None, "no round trip offline");
        assert!(
            parts(ScreenState::Reconnecting)
                .0
                .starts_with("Reconnecting")
        );
    }
}
