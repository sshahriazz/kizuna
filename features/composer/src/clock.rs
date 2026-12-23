//! The person's calendar, for when a message is scheduled: the host builds it from the device's
//! time zone and installs it, as it does for the other features (none depends on another). The
//! composer's wall clock is the host's too ([`crate::WallClock`]).

use std::sync::Arc;

use gpui::{App, Global};
use kizuna_client_view::channel::Calendar;

struct Installed(Arc<Calendar>);

impl Global for Installed {}

/// Installs `calendar` for every composer.
pub fn set_calendar(calendar: Calendar, cx: &mut App) {
    cx.set_global(Installed(Arc::new(calendar)));
}

/// The installed calendar, or UTC with English dates.
pub(crate) fn calendar(cx: &App) -> Arc<Calendar> {
    cx.try_global::<Installed>()
        .map_or_else(|| Arc::new(Calendar::default()), |c| Arc::clone(&c.0))
}
