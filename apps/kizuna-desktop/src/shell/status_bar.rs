//! The status bar along the foot of the window: the connection (a pill:
//! connecting, connected, reconnecting, offline), its round trip, and
//! whether every change is synced. Screen readers can read it as one
//! status line, and hear each change of the connection from the live
//! region next to it (the session's announcement, slice 1.11).
//!
//! It follows the session (`kizuna-session`), unless a developer forced a
//! screen state (Developer → Screen state): then it shows what that state
//! would.

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled,
    div, px,
};
use kizuna_session::Status;
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{Theme, TypographyExt, a11y, typography};

/// Height of the bar.
pub const HEIGHT: f32 = 24.0;

/// How the pill's dot looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Waiting,
    Down,
}

/// What the bar says: the pill, the round trip in ms (if connected), the
/// sync state and the dot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub pill: String,
    pub rtt: Option<u128>,
    pub sync: String,
    pub tone: Tone,
}

/// What a forced screen state would show (Developer → Screen state).
#[must_use]
pub fn forced_parts(state: ScreenState) -> Parts {
    let (pill, rtt, sync, tone) = match state {
        ScreenState::Offline => ("Offline", None, "3 changes waiting to send", Tone::Down),
        ScreenState::Reconnecting => (
            "Reconnecting…",
            None,
            "Changes send when back",
            Tone::Waiting,
        ),
        ScreenState::Loading => ("Connecting…", None, "Syncing", Tone::Waiting),
        _ => ("Connected", Some(12), "All changes synced", Tone::Good),
    };
    Parts {
        pill: pill.into(),
        rtt,
        sync: sync.into(),
        tone,
    }
}

/// What the connection shows: `waiting` commands in the outbox, `sending`
/// sent and not yet answered.
#[must_use]
pub fn live_parts(status: Status, waiting: usize, sending: usize) -> Parts {
    let tone = match status {
        Status::Connected { .. } => Tone::Good,
        Status::Offline => Tone::Down,
        Status::Connecting | Status::Reconnecting { .. } => Tone::Waiting,
    };
    let rtt = match status {
        Status::Connected { rtt } if !rtt.is_zero() => Some(rtt.as_millis()),
        _ => None,
    };
    let sync = match (waiting, sending) {
        (1, _) => "1 change waiting to send".to_owned(),
        (0, 0) => "All changes synced".to_owned(),
        (0, _) => "Sending…".to_owned(),
        (n, _) => format!("{n} changes waiting to send"),
    };
    Parts {
        pill: kizuna_session::status_label(status),
        rtt,
        sync,
        tone,
    }
}

/// The bar's parts now.
#[must_use]
pub fn parts(cx: &App) -> Parts {
    if let Some(state) = screen::forced(cx) {
        return forced_parts(state);
    }
    match kizuna_session::session(cx) {
        Some(s) => {
            let s = s.read(cx);
            live_parts(s.status(), s.waiting(), s.unanswered())
        }
        None => forced_parts(ScreenState::Populated),
    }
}

pub fn status_bar(theme: &Theme, cx: &App) -> impl IntoElement + use<> {
    let c = theme.colors;
    let Parts {
        pill,
        rtt,
        sync,
        tone,
    } = parts(cx);
    let dot = match tone {
        Tone::Down => c.danger,
        Tone::Waiting => c.warning,
        Tone::Good => c.success,
    };
    let rtt_text = rtt.map(|ms| format!("{ms} ms"));
    let label = match &rtt_text {
        Some(rtt) => format!("{pill}, round trip {rtt}. {sync}."),
        None => format!("{pill}. {sync}."),
    };
    // What screen readers hear when the connection changes (the same words
    // again get a no-break space, so they are said again).
    let announcement = kizuna_session::session(cx).and_then(|s| {
        s.read(cx).announcement().map(|a| {
            let text = if a.serial.is_multiple_of(2) {
                format!("{}\u{a0}", a.text)
            } else {
                a.text.to_string()
            };
            a11y::live_region("announcement", text, a.urgent)
        })
    });
    div()
        .id("status-bar")
        .debug_selector(|| "status-bar".into())
        .relative()
        .child(kizuna_ui_kit::screen::marker("shell.status-bar", cx))
        .children(announcement)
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
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn the_bar_follows_the_connection() {
        let connected = Status::Connected {
            rtt: Duration::from_millis(12),
        };
        assert_eq!(
            live_parts(connected, 0, 0),
            Parts {
                pill: "Connected".into(),
                rtt: Some(12),
                sync: "All changes synced".into(),
                tone: Tone::Good,
            }
        );
        assert_eq!(live_parts(connected, 0, 1).sync, "Sending…");
        let offline = live_parts(Status::Offline, 2, 2);
        assert_eq!(
            (offline.rtt, offline.tone),
            (None, Tone::Down),
            "no round trip"
        );
        assert_eq!(offline.sync, "2 changes waiting to send");
        let retry = Status::Reconnecting {
            attempt: 3,
            retry_at: Instant::now(),
        };
        assert_eq!(live_parts(retry, 0, 0).pill, "Reconnecting (try 3)…");
    }

    #[test]
    fn a_forced_state_shows_what_it_would() {
        assert_eq!(forced_parts(ScreenState::Offline).tone, Tone::Down);
        assert!(
            forced_parts(ScreenState::Reconnecting)
                .pill
                .starts_with("Reconnecting")
        );
    }
}
