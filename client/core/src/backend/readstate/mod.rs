//! Read state (C23): where the person has read each conversation and its
//! mention count (slice 8.3), here; the inbox and the alerts that ask for
//! an OS notification (13.1, 13.2: `inbox`); mutes, levels, the do not
//! disturb schedule and the email digest (8.3, 13.3, 13.4: `prefs`). The
//! contract owns each rule and each word; these are the shapes the app
//! keeps, and what the server pushes about them ([`ReadStatePush`]).

mod inbox;
mod prefs;
#[cfg(test)]
mod tests;

pub use self::inbox::{
    Alert, AlertKind, AlertSummary, InboxCounts, Notification, NotificationId, NotificationKind,
    NotificationTarget, NotificationsPage, NotificationsQuery, NotificationsUpdated,
};
pub use self::prefs::{
    DndSchedule, EmailDigest, Level, LevelPref, LocalTime, NotificationPref, NotificationPrefs,
    PrefScope,
};
use super::{ChannelId, MessageId, WorkspaceId};

/// Limits and the server's words for read state's commands, for the app
/// to check before sending and to show what the server would.
pub mod limits {
    pub use kizuna_contract_readstate::{
        ALL_DAYS, BAD_SCHEDULE, CANT_MUTE, DAY_MINUTES, MARKS_MAX, NOTIFICATION_IDS_MAX,
        NOTIFICATIONS_PAGE_DEFAULT, NOTIFICATIONS_PAGE_MAX, ONE_TARGET, PREFS_MAX, TIMEZONE_MAX,
        TOO_MANY_MARKS, TOO_MANY_NOTIFICATIONS, TOO_MANY_PREFS, WORKSPACES_MAX,
    };
}

/// Where the person has read a conversation (a channel, DM or thread) and
/// how many mentions of them wait there (the catalog's `ReadState`), as
/// the server keeps it: read up to `last_read_seq`; never read, where
/// they joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadState {
    pub channel: ChannelId,
    /// `None`: a DM or group DM (or a DM's thread).
    pub workspace: Option<WorkspaceId>,
    /// Read up to this seq (0: nothing read).
    pub last_read_seq: u64,
    /// The newest message read, when the mark reached the head then.
    pub last_read_message: Option<MessageId>,
    /// Direct mentions and replies not read yet (and, counted when
    /// fetched, `@channel` and role mentions; in a DM every message from
    /// someone else).
    pub mention_count: u32,
    /// The seq of the newest mention counted (0: none).
    pub last_mention_seq: u64,
}

impl ReadState {
    /// Read up to `seq` here, as the server's mark: forward only, and the
    /// mentions are cleared once read past the newest. True if it moved.
    pub fn read_to(&mut self, seq: u64) -> bool {
        if seq <= self.last_read_seq {
            return false;
        }
        self.last_read_seq = seq;
        if self.last_mention_seq <= seq {
            self.mention_count = 0;
        }
        true
    }
}

/// One conversation read up to `seq` (`readstate.mark_read`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadMark {
    pub channel: ChannelId,
    pub seq: u64,
}

/// Whether `marks` go in one `readstate.mark_read`: at most
/// [`limits::MARKS_MAX`].
///
/// # Errors
/// [`limits::TOO_MANY_MARKS`].
pub fn check_marks(marks: &[ReadMark]) -> Result<(), &'static str> {
    if marks.len() > limits::MARKS_MAX {
        return Err(limits::TOO_MANY_MARKS);
    }
    Ok(())
}

/// What the server pushes about read state, the inbox and the
/// preferences (`readstate.*` events).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadStatePush {
    /// Conversations read on another device, or a new mention counted
    /// (`readstate.read_state_updated`): each state as the server keeps
    /// it now.
    ReadStates(Vec<ReadState>),
    /// Someone mentioned, replied to or reacted to the person
    /// (`readstate.notification_created`, slice 13.1).
    NotificationCreated(Box<Notification>),
    /// Notifications read or unread on another device, or taken away (a
    /// reaction undone, a message deleted): `readstate.notification_updated`.
    NotificationsUpdated(NotificationsUpdated),
    /// The server's half of `should_notify` (`readstate.alert`, 13.2): an
    /// OS notification this device may post.
    Alert(Box<Alert>),
    /// The preferences in force now, whole, changed on another device
    /// (`readstate.notification_prefs_updated`).
    Prefs(NotificationPrefs),
}
