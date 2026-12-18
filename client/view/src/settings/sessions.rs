//! Settings → Sessions and devices (slice 3.3; the sample's page): where the person is signed
//! in, this device first, then the most recently used, as the server last said
//! (`identity.fetch_sessions`, kept current by its pushes). Each row says the device, the app
//! and its platform, where (slice 3.7: the city, from DB-IP Lite) and when it was last used;
//! every row but this device's can be revoked.

use std::sync::Arc;

use kizuna_client_core::backend::{DeviceSession, DeviceSessionId, Platform};
use kizuna_client_engine::{Engine, Topic};

use super::{Loading, words};
use crate::ViewModel;
use crate::channel::Calendar;

/// Minutes a session's last use still counts as now.
const NOW_MINUTES: i64 = 5;

/// What the sessions page reads beyond the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionsArgs {
    /// The wall clock's minute, as Unix ms (the host's; "2 hours ago" changes with it).
    pub now_ms: i64,
    pub calendar: Arc<Calendar>,
}

/// One session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub id: DeviceSessionId,
    /// "MacBook Pro" ([`words::UNKNOWN_DEVICE`] when the app said none).
    pub device: String,
    /// "Kizuna 0.4.2 for macOS".
    pub app: String,
    /// "Lagos, Nigeria"; empty when unknown.
    pub place: String,
    /// "Active now", "2 hours ago".
    pub seen: String,
    pub this_device: bool,
    /// A phone or tablet (its row shows `device-mobile`, not `device-desktop`).
    pub mobile: bool,
    /// "MacBook Pro, Kizuna 0.4.2 for macOS, Lagos, Nigeria, Active now, this device".
    pub label: String,
    /// The revoke button's name: "Revoke MacBook Pro".
    pub revoke_label: String,
    /// The revoke question's body.
    pub revoke_body: String,
}

/// The sessions page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionsModel {
    pub state: Loading,
    pub rows: Vec<SessionRow>,
    /// The server's words for a failed fetch.
    pub error: Option<String>,
    /// Sessions other than this device's (the sign-out-others button and its question).
    pub others: usize,
    /// The sign-out-others question's body.
    pub others_body: String,
}

impl ViewModel for SessionsModel {
    type Args = SessionsArgs;

    fn topics(_: &Engine, _: &Self::Args) -> Vec<Topic> {
        vec![Topic::Sessions]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let store = engine.sessions();
        let rows: Vec<SessionRow> = store
            .list()
            .iter()
            .map(|s| row(s, args.now_ms, &args.calendar))
            .collect();
        let state = if store.loaded() {
            Loading::Ready
        } else if store.error().is_some() && !store.fetching() {
            Loading::Failed
        } else {
            Loading::Loading
        };
        let others = rows.iter().filter(|r| !r.this_device).count();
        Self {
            state,
            error: store.error().map(str::to_owned),
            others,
            others_body: others_body(others),
            rows,
        }
    }
}

/// How the platform is named ("macOS").
#[must_use]
pub const fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Macos => "macOS",
        Platform::Windows => "Windows",
        Platform::Linux => "Linux",
        Platform::Ios => "iOS",
        Platform::Android => "Android",
        Platform::Other | Platform::Unspecified => "another system",
    }
}

/// When a session was last used, seen at `now_ms`: "Active now" for this device and within
/// five minutes, else "2 hours ago", "3 days ago", "on 18 November".
#[must_use]
pub fn seen(last_ms: i64, now_ms: i64, this_device: bool, calendar: &Calendar) -> String {
    let minutes = now_ms.saturating_sub(last_ms) / 60_000;
    if this_device || minutes < NOW_MINUTES {
        return words::ACTIVE_NOW.to_owned();
    }
    calendar.ago(last_ms, now_ms).1
}

fn row(s: &DeviceSession, now_ms: i64, calendar: &Calendar) -> SessionRow {
    let device = if s.device_name.trim().is_empty() {
        words::UNKNOWN_DEVICE.to_owned()
    } else {
        s.device_name.clone()
    };
    let app = if s.app_version.is_empty() {
        format!("Kizuna for {}", platform_name(s.platform))
    } else {
        format!("Kizuna {} for {}", s.app_version, platform_name(s.platform))
    };
    let seen = seen(s.last_seen_at_ms, now_ms, s.is_current, calendar);
    let mut parts = vec![device.clone(), app.clone()];
    if !s.place.is_empty() {
        parts.push(s.place.clone());
    }
    parts.push(seen.clone());
    if s.is_current {
        parts.push(words::THIS_DEVICE.to_lowercase());
    }
    let described = if s.place.is_empty() {
        format!("{device} ({app})")
    } else {
        format!("{device} ({app}, {})", s.place)
    };
    SessionRow {
        id: s.id,
        revoke_label: format!("{} {device}", words::REVOKE),
        revoke_body: format!(
            "{described} will be signed out at once. Signing in there again needs your passkey or password."
        ),
        label: parts.join(", "),
        place: s.place.clone(),
        seen,
        this_device: s.is_current,
        mobile: matches!(s.platform, Platform::Ios | Platform::Android),
        device,
        app,
    }
}

fn others_body(others: usize) -> String {
    let who = if others == 1 {
        "Your other session".to_owned()
    } else {
        format!("Your {others} other sessions")
    };
    format!("{who} will be signed out at once. This device stays signed in.")
}
