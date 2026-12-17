//! What this device says about OS notifications (the catalog's `DeviceNotificationPrefs`):
//! desktop notifications on or off here, kept between runs in the device's prefs folder (not
//! the person's: another person signing in here keeps the device's choice). On until turned
//! off. Sounds wait for the OS notifications' sound option (F-S10).

use gpui::{App, Global};
use kizuna_session::Prefs;
use serde::{Deserialize, Serialize};

/// The file it is kept in.
const FILE: &str = "notifications";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    desktop: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self { desktop: true }
    }
}

/// This device's notification settings, app-wide.
#[derive(Default)]
struct Device {
    prefs: Option<Prefs>,
    saved: Saved,
}

impl Global for Device {}

/// Reads what this device last chose from `prefs` (none: kept in memory only).
pub fn install(prefs: Option<Prefs>, cx: &mut App) {
    let saved = prefs
        .as_ref()
        .and_then(|p| p.load::<Saved>(FILE))
        .unwrap_or_default();
    cx.set_global(Device { prefs, saved });
}

/// Desktop notifications are on here.
#[must_use]
pub fn desktop(cx: &App) -> bool {
    cx.try_global::<Device>()
        .map_or_else(|| Saved::default().desktop, |d| d.saved.desktop)
}

/// Turns desktop notifications on or off here, and keeps it.
pub fn set_desktop(on: bool, cx: &mut App) {
    let device = cx.default_global::<Device>();
    device.saved.desktop = on;
    if let Some(prefs) = &device.prefs
        && let Err(err) = prefs.save(FILE, &device.saved)
    {
        // The choice holds until the app quits.
        log::warn!("keeping the notification settings: {err}");
    }
}
