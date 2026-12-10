//! Read state's commands and replies (C23): marking read, every
//! conversation's position and mention count, the inbox, and the
//! notification preferences.

use super::{Command, Reply};
use crate::backend::WorkspaceId;
use crate::backend::readstate::{
    NotificationPrefs, NotificationTarget, NotificationsPage, NotificationsQuery,
    NotificationsUpdated, ReadMark, ReadState,
};

/// What the app asks of read state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadStateCommand {
    /// Read up to each mark (`readstate.mark_read`): forward only, clamped
    /// to each conversation's newest message, for the ones the person can
    /// see; the other sessions hear what moved. At most
    /// [`limits::MARKS_MAX`](crate::backend::readstate::limits::MARKS_MAX)
    /// ([`check_marks`](crate::backend::readstate::check_marks)).
    MarkRead { marks: Vec<ReadMark> },
    /// Every conversation's position and mention count
    /// (`readstate.fetch_read_states`): in `workspace`, or (`None`) in
    /// every one, the DMs and the threads followed.
    FetchReadStates { workspace: Option<WorkspaceId> },
    /// A page of the inbox (`readstate.fetch_notifications`, slice 13.1).
    FetchNotifications(NotificationsQuery),
    /// Notifications read or unread (`readstate.set_notifications_read`);
    /// check the target first ([`NotificationTarget::check`]).
    SetNotificationsRead {
        target: NotificationTarget,
        read: bool,
    },
    /// The preferences in force (`readstate.fetch_notification_prefs`).
    FetchNotificationPrefs,
    /// Mute, unmute, set levels, the schedule or the digest
    /// (`readstate.set_notification_prefs`); check it first
    /// ([`NotificationPrefs::check`]).
    SetNotificationPrefs(NotificationPrefs),
}

/// Read state's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadStateReply {
    /// The states that moved ([`ReadStateCommand::MarkRead`]; none if
    /// nothing did).
    Marked(Vec<ReadState>),
    /// Every conversation asked for ([`ReadStateCommand::FetchReadStates`]).
    ReadStates(Vec<ReadState>),
    /// A page of the inbox.
    Notifications(NotificationsPage),
    /// What changed, with the unread counts now.
    NotificationsUpdated(NotificationsUpdated),
    /// The preferences in force, whole ([`ReadStateCommand::FetchNotificationPrefs`]).
    NotificationPrefs(NotificationPrefs),
    /// What was set ([`ReadStateCommand::SetNotificationPrefs`]): the
    /// mutes and levels asked, the schedule and digest if asked.
    NotificationPrefsSet(NotificationPrefs),
}

impl From<ReadStateCommand> for Command {
    fn from(command: ReadStateCommand) -> Self {
        Self::ReadState(command)
    }
}

impl From<ReadStateReply> for Reply {
    fn from(reply: ReadStateReply) -> Self {
        Self::ReadState(reply)
    }
}
