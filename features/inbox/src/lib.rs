//! The inbox and notifications, live (work-list S10; docs/04 §9.11, CLIENT-WORK V4.3): the
//! inbox's view models are `kizuna_client_view::inbox`'s; this crate draws them from the kit and
//! hands the engine its intents.
//!
//! - [`InboxScreen`]: the main pane's Inbox. Filter chips (All, Mentions, Replies, Reactions
//!   with their unread counts), "Mark all read" and the notification settings, then the
//!   chosen filter's notifications as tall rows (who, what, where, when; unread or not), older
//!   ones loading as the list nears its end. Enter (or a click) opens one where it happened
//!   and marks it read; M marks it read or unread. The skeleton while the first page loads,
//!   the screen error with Try again if it failed, each filter's empty state.
//! - **Invites received** ([`invites`], G27): a row over the notifications while any invite
//!   waits, opening the list (Accept, Decline) in a dialog; an invite that arrives is posted
//!   through the OS too.
//! - [`Alerts`]: OS notifications. Each alert the server sends (`readstate.alert`) is posted
//!   through the OS (GPUI's system notifications; never the engine) when this device's half
//!   of `should_notify` agrees: desktop notifications on here, its conversation not open and
//!   focused, not muted, and do not disturb not holding it (its schedule read in its own
//!   zone; an urgent mention passes). "Mark as read" and "Reply" answer from the OS; a click
//!   opens where it happened. It also asks for the inbox's counts and the preferences once
//!   someone is signed in, so the sidebar's count and the bells are right from the start.
//! - [`LevelButton`]: the channel header's Notifications button: `bell` (`bell-off` while the
//!   channel alerts nothing), swinging on unmute, opening the level menu (Use default, All
//!   new messages, Mentions and direct messages, Nothing), then Notification settings.
//! - The settings dialog ([`settings`]): desktop notifications on this device, the level
//!   everywhere ("Notify me about") and the do not disturb schedule's button; the schedule's
//!   dialog ([`schedule`]): on or off, from and to, the days, urgent mentions, in your zone.
//!
//! Not built here yet (F-S10 in docs/CLIENT-WORK.md): sounds, the in-app preview toast,
//! opening a DM's or thread's notification in its own screen, jumping to the message, the
//! inbox past `Window::MAX_ROWS` rows (the virtual list), the inbox icon's dip and ⌘⇧I.

mod alerts;
mod clock;
pub mod device;
pub mod invites;
mod level;
mod rows;
pub mod schedule;
mod screen;
pub mod settings;
mod sync;

use gpui::{App, actions};
use kizuna_ui_kit::Shortcut;
use kizuna_ui_kit::shortcuts;

pub use alerts::{Alerts, AlertsEvent, Focused};
pub use clock::{Clock, ZoneClock, set_clock};
pub use kizuna_client_view::inbox::Target;
pub use level::LevelButton;
pub use screen::{InboxEvent, InboxScreen};

/// Each view's name in the render counts (`kizuna_session::rendered`).
pub mod names {
    /// The inbox screen.
    pub const SCREEN_VIEW: &str = "inbox";
    /// The channel header's Notifications button.
    pub const LEVEL_VIEW: &str = "notification-level";
}

actions!(
    notifications,
    [
        /// Mark the focused inbox row read, or unread again (M).
        ToggleRead
    ]
);

/// The inbox list's key context.
pub(crate) const INBOX_LIST: &str = "InboxList";

/// The inbox's shortcuts (the sample's).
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

/// Registers the inbox's shortcuts with the app's and binds them. Call once at startup, after
/// the kit's `init`.
pub fn init(cx: &mut App) {
    shortcuts::register(cx, shortcuts());
    shortcuts::apply(cx);
}
