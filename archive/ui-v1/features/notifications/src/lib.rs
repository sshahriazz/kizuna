//! Notifications (slice 1.10, §6.3 "Notifications"):
//!
//! - [`Inbox`]: the main pane's Inbox. Mentions, replies and reactions to
//!   your messages, filtered by tab; Enter opens one where it happened
//!   (and marks it read), M marks it read or unread.
//! - [`OsNotification`]: a banner that looks like the desktop notification
//!   Kizuna will post ("Preview a notification" in the Inbox shows it).
//! - [`DndSchedule`]: when notifications pause by themselves (a dialog's
//!   content; the shell adds Cancel and Save).
//!
//! The notifications are mock data ([`mock`]); people and channels come
//! from `client-core::mock`.

mod dnd;
mod inbox;
pub mod mock;
mod os;

pub use dnd::{
    DAYS, DndSchedule, DndScheduleEvent, Schedule, clock, save_schedule, saved_schedule,
};
pub use inbox::{Inbox, InboxEvent, InboxItem, InboxKind, InboxTab, InboxTarget};
pub use os::{Notice, NotificationEvent, OsNotification, sample};

use gpui::actions;
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::screen::{Place, ScreenInfo};

/// The area every screen here belongs to (§6.3).
const AREA: &str = "Notifications";

/// This crate's parts of the inventory (§6.3 "Notifications").
pub const SCREENS: [ScreenInfo; 3] = [
    ScreenInfo {
        id: "notifications.inbox",
        name: "Inbox",
        area: AREA,
        place: Place::Main,
        covers: &[
            "Inbox",
            "Inbox › mentions",
            "Inbox › replies",
            "Inbox › reactions",
        ],
        path: "Sidebar → Inbox (⌘⇧I)",
    },
    ScreenInfo {
        id: "notifications.os",
        name: "OS notification",
        area: AREA,
        place: Place::Overlay,
        covers: &["OS notification"],
        path: "Inbox → Preview a notification",
    },
    ScreenInfo {
        id: "notifications.dnd-schedule",
        name: "Do not disturb schedule",
        area: AREA,
        place: Place::Overlay,
        covers: &["DND schedule"],
        path: "Your menu → Do not disturb schedule",
    },
];

actions!(
    notifications,
    [
        /// Mark the focused Inbox item read, or unread again (M).
        ToggleRead
    ]
);

/// Key context of the Inbox's list.
pub(crate) const INBOX_LIST: &str = "InboxList";

/// The Inbox's shortcuts (register them with the app's).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new::<ToggleRead>(
        "notifications.toggle-read",
        "Mark read or unread",
        "Inbox",
        "m",
        Some(INBOX_LIST),
    )]
}

#[cfg(test)]
mod tests;
