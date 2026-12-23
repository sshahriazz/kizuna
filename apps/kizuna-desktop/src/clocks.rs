//! The features' clocks: the system's time in this device's zone, each feature's own (a feature
//! never depends on another) from the one device calendar. The device may change its time zone
//! while the app runs (a flight, a setting): the window coming to the front reads it again, so
//! the do not disturb schedule and what a time says are the new zone's.

use std::sync::Arc;

use gpui::{App, Global};

use crate::calendar;

/// The zone the clocks were last installed for.
struct Installed(String);

impl Global for Installed {}

/// Installs every feature's clock.
pub fn install(cx: &mut App) {
    let zone = calendar::device_zone_name();
    kizuna_feature_messaging::set_clock(
        kizuna_feature_messaging::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_inbox::set_clock(
        kizuna_feature_inbox::Clock::system(
            calendar::device(),
            zone.clone(),
            Arc::new(calendar::local_in),
        ),
        cx,
    );
    kizuna_feature_people::set_clock(
        kizuna_feature_people::Clock::system(calendar::device(), Arc::new(calendar::offset_in)),
        cx,
    );
    kizuna_feature_settings::set_clock(
        kizuna_feature_settings::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_threads::set_clock(
        kizuna_feature_threads::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_channels::set_clock(
        kizuna_feature_channels::Clock::system(calendar::device()),
        cx,
    );
    kizuna_feature_composer::set_calendar(calendar::device(), cx);
    kizuna_feature_search::set_clock(kizuna_feature_search::Clock::system(calendar::device()), cx);
    kizuna_feature_forum::set_clock(kizuna_feature_forum::Clock::system(calendar::device()), cx);
    kizuna_feature_onboarding::set_clock(kizuna_feature_onboarding::Clock::system(), cx);
    kizuna_feature_workspaces::set_clock(kizuna_feature_workspaces::Clock::system(), cx);
    kizuna_feature_admin::set_clock(kizuna_feature_admin::Clock::system(calendar::device()), cx);
    cx.set_global(Installed(zone));
}

/// Installs them again if this device's zone isn't the one they were installed for (never where
/// nothing installed them: a test's own clocks stay).
pub fn follow_zone(cx: &mut App) {
    let moved = cx
        .try_global::<Installed>()
        .is_some_and(|installed| installed.0 != calendar::device_zone_name());
    if moved {
        install(cx);
    }
}
