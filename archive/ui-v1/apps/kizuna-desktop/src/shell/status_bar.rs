//! The status bar along the foot of the window: the connection (a pill:
//! connecting, connected, reconnecting, offline), its round trip, whether
//! every change is synced and, after the server refused something for
//! going too fast, "Slow down" with the seconds left (slice 2.3). Screen readers can read it as one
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
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, TypographyExt, a11y, badge, typography};

/// Height of the bar.
pub const HEIGHT: f32 = 24.0;

/// How the connection's dot looks: the kit's one [`Tone`] (good: connected;
/// warning: waiting; danger: down).
pub use kizuna_ui_kit::badge::Tone;

/// What the bar says: the pill, the round trip in ms (if connected), the
/// sync state, the dot, and the seconds until commands may go again (if
/// rate-limited).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub pill: String,
    pub rtt: Option<u128>,
    pub sync: String,
    pub tone: Tone,
    pub slow_down: Option<u64>,
}

/// What a forced screen state would show (Developer → Screen state).
#[must_use]
pub fn forced_parts(state: ScreenState) -> Parts {
    let (pill, rtt, sync, tone) = match state {
        ScreenState::Offline => ("Offline", None, "3 changes waiting to send", Tone::Danger),
        ScreenState::Reconnecting => (
            "Reconnecting…",
            None,
            "Changes send when back",
            Tone::Warning,
        ),
        ScreenState::Loading => ("Connecting…", None, "Syncing", Tone::Warning),
        _ => ("Connected", Some(12), "All changes synced", Tone::Good),
    };
    Parts {
        pill: pill.into(),
        rtt,
        sync: sync.into(),
        tone,
        slow_down: None,
    }
}

/// What the connection shows: `waiting` commands in the outbox, `sending`
/// sent and not yet answered, `slow_down` seconds until commands may go
/// again.
#[must_use]
pub fn live_parts(status: Status, waiting: usize, sending: usize, slow_down: Option<u64>) -> Parts {
    let tone = match status {
        Status::Connected { .. } => Tone::Good,
        Status::Offline => Tone::Danger,
        Status::Connecting | Status::Reconnecting { .. } => Tone::Warning,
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
        slow_down,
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
            let slow_down = s
                .slow_down(cx.background_executor().now())
                .map(kizuna_session::seconds);
            live_parts(s.status(), s.waiting(), s.unanswered(), slow_down)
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
        slow_down,
    } = parts(cx);
    let rtt_text = rtt.map(|ms| format!("{ms} ms"));
    let slow_text = slow_down.map(|secs| format!("Slow down · {secs} s"));
    let mut label = match &rtt_text {
        Some(rtt) => format!("{pill}, round trip {rtt}. {sync}."),
        None => format!("{pill}. {sync}."),
    };
    if let Some(secs) = slow_down {
        let unit = if secs == 1 { "second" } else { "seconds" };
        label.push_str(&format!(" Slow down: you can send again in {secs} {unit}."));
    }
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
                    badge::status(pill.clone(), tone, theme)
                        .id("connection")
                        .role(Role::Label)
                        .aria_label(pill),
                )
                .children(rtt_text.map(|rtt| a11y::text("rtt", rtt))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(space::S2))
                .children(slow_text.map(|text| {
                    badge::status(text.clone(), Tone::Warning, theme)
                        .id("slow-down")
                        .debug_selector(|| "status-bar.slow-down".into())
                        .role(Role::Label)
                        .aria_label(text)
                }))
                .child(a11y::text("sync", sync)),
        )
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
            live_parts(connected, 0, 0, None),
            Parts {
                pill: "Connected".into(),
                rtt: Some(12),
                sync: "All changes synced".into(),
                tone: Tone::Good,
                slow_down: None,
            }
        );
        assert_eq!(live_parts(connected, 0, 0, Some(4)).slow_down, Some(4));
        assert_eq!(live_parts(connected, 0, 1, None).sync, "Sending…");
        let offline = live_parts(Status::Offline, 2, 2, None);
        assert_eq!(
            (offline.rtt, offline.tone),
            (None, Tone::Danger),
            "no round trip"
        );
        assert_eq!(offline.sync, "2 changes waiting to send");
        let retry = Status::Reconnecting {
            attempt: 3,
            retry_at: Instant::now(),
        };
        assert_eq!(live_parts(retry, 0, 0, None).pill, "Reconnecting (try 3)…");
    }

    #[test]
    fn a_forced_state_shows_what_it_would() {
        assert_eq!(forced_parts(ScreenState::Offline).tone, Tone::Danger);
        assert!(
            forced_parts(ScreenState::Reconnecting)
                .pill
                .starts_with("Reconnecting")
        );
    }
}
