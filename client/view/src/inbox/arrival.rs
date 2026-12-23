//! Whether a notification that has just come dips the Inbox shortcut's icon
//! (docs/04 §8.6 `inbox`): a new mention of you or a reply to you, not a
//! reaction; one in a muted channel only if it mentions you; none while do
//! not disturb holds alerts. That the window is in front and the shortcut
//! in sight is the host's to know, and the icon itself keeps to once per
//! `icon-quiet`.

use kizuna_client_core::backend::{LocalTime, Notification, NotificationKind};
use kizuna_client_engine::Engine;

/// Whether `new` does, at `now_ms` (`local`: now in the schedule's zone).
#[must_use]
pub fn dips(engine: &Engine, new: &Notification, now_ms: i64, local: Option<LocalTime>) -> bool {
    let muted = || {
        engine
            .notifications()
            .channel_muted(new.channel, new.workspace, now_ms)
    };
    let tells = match new.kind {
        NotificationKind::Mention => true,
        NotificationKind::Reply => !muted(),
        NotificationKind::Reaction => false,
    };
    tells && !new.read && !engine.dnd_active(now_ms, local)
}
