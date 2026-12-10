//! Read state's commands (C23), built here as the rest of `requests`.

use kizuna_client_core::backend::{
    Command, NotificationPrefs, NotificationTarget, NotificationsQuery, ReadMark, ReadStateCommand,
};

fn readstate(command: ReadStateCommand) -> Command {
    Command::ReadState(command)
}

/// `readstate.mark_read`: at most `MARKS_MAX` marks.
pub(crate) fn mark_read(marks: Vec<ReadMark>) -> Command {
    readstate(ReadStateCommand::MarkRead { marks })
}

/// `readstate.fetch_read_states`: every conversation's.
pub(crate) fn fetch_read_states() -> Command {
    readstate(ReadStateCommand::FetchReadStates { workspace: None })
}

/// `readstate.fetch_notifications`: a page of the inbox.
pub(crate) fn fetch_notifications(query: NotificationsQuery) -> Command {
    readstate(ReadStateCommand::FetchNotifications(query))
}

/// `readstate.set_notifications_read` (the target checked).
pub(crate) fn set_notifications_read(target: NotificationTarget, read: bool) -> Command {
    readstate(ReadStateCommand::SetNotificationsRead { target, read })
}

/// `readstate.fetch_notification_prefs`.
pub(crate) fn fetch_notification_prefs() -> Command {
    readstate(ReadStateCommand::FetchNotificationPrefs)
}

/// `readstate.set_notification_prefs` (checked).
pub(crate) fn set_notification_prefs(prefs: NotificationPrefs) -> Command {
    readstate(ReadStateCommand::SetNotificationPrefs(prefs))
}
