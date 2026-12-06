//! Contract for read state (slice 8.3; docs/03 §5.6, ADR 036) and the
//! inbox (13.1): the protobuf payloads of the readstate commands and
//! events on the WebSocket gateway, from `proto/kizuna/readstate/v1/*.proto`
//! (the op tables are there).

/// Generated from `proto/kizuna/readstate/v1/*.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.readstate.v1.rs"));
}

pub use generated::{
    Alert, AlertKind, FetchNotificationPrefs, FetchNotifications, FetchReadStates, InboxCounts,
    MarkRead, Notification, NotificationKind, NotificationPref, NotificationPrefs, Notifications,
    NotificationsUpdated, ReadMark, ReadState, ReadStates, ScopeKind, SetNotificationPrefs,
    SetNotificationsRead,
};
pub use prost::Message;

/// `Command.type`: [`MarkRead`] → [`ReadStates`] (signed in).
pub const MARK_READ: &str = "readstate.mark_read";
/// `Command.type`: [`FetchReadStates`] → [`ReadStates`] (signed in).
pub const FETCH_READ_STATES: &str = "readstate.fetch_read_states";
/// `Command.type`: [`SetNotificationPrefs`] → [`NotificationPrefs`].
pub const SET_NOTIFICATION_PREFS: &str = "readstate.set_notification_prefs";
/// `Command.type`: [`FetchNotificationPrefs`] → [`NotificationPrefs`].
pub const FETCH_NOTIFICATION_PREFS: &str = "readstate.fetch_notification_prefs";
/// `Event.type`: [`ReadStates`] that changed.
pub const READ_STATE_UPDATED: &str = "readstate.read_state_updated";
/// `Event.type`: [`NotificationPrefs`] in force after a change.
pub const NOTIFICATION_PREFS_UPDATED: &str = "readstate.notification_prefs_updated";
/// [`ReadStates`] as the reply's `Any`.
pub const READ_STATES_TYPE: &str = "type.googleapis.com/kizuna.readstate.v1.ReadStates";
/// [`NotificationPrefs`] as the reply's `Any`.
pub const NOTIFICATION_PREFS_TYPE: &str =
    "type.googleapis.com/kizuna.readstate.v1.NotificationPrefs";

/// `Command.type`: [`FetchNotifications`] → [`Notifications`] (13.1).
pub const FETCH_NOTIFICATIONS: &str = "readstate.fetch_notifications";
/// `Command.type`: [`SetNotificationsRead`] → [`NotificationsUpdated`].
pub const SET_NOTIFICATIONS_READ: &str = "readstate.set_notifications_read";
/// `Event.type`: a new [`Notification`].
pub const NOTIFICATION_CREATED: &str = "readstate.notification_created";
/// `Event.type`: an [`Alert`]: raise an OS notification (13.2).
pub const ALERT: &str = "readstate.alert";
/// `Event.type`: [`NotificationsUpdated`].
pub const NOTIFICATION_UPDATED: &str = "readstate.notification_updated";
/// [`Notifications`] as the reply's `Any`.
pub const NOTIFICATIONS_TYPE: &str = "type.googleapis.com/kizuna.readstate.v1.Notifications";
/// [`NotificationsUpdated`] as the reply's `Any`.
pub const NOTIFICATIONS_UPDATED_TYPE: &str =
    "type.googleapis.com/kizuna.readstate.v1.NotificationsUpdated";
/// The most notifications one page gives.
pub const NOTIFICATIONS_PAGE_MAX: u32 = 100;
/// A page when none is asked for.
pub const NOTIFICATIONS_PAGE_DEFAULT: u32 = 50;
/// The most ids one [`SetNotificationsRead`] names.
pub const NOTIFICATION_IDS_MAX: usize = 100;
/// [`SetNotificationsRead`] names none, or more than one, of ids, all and
/// a conversation.
pub const ONE_TARGET: &str = "Choose which notifications.";
/// More than [`NOTIFICATION_IDS_MAX`] ids.
pub const TOO_MANY_NOTIFICATIONS: &str = "Too many notifications at once.";

/// The most marks one [`MarkRead`] carries.
pub const MARKS_MAX: usize = 200;
/// The most preferences one [`SetNotificationPrefs`] carries.
pub const PREFS_MAX: usize = 50;
/// The most workspaces one [`FetchReadStates`] names.
pub const WORKSPACES_MAX: usize = 100;
/// More than [`MARKS_MAX`] marks.
pub const TOO_MANY_MARKS: &str = "Too many read marks at once.";
/// More than [`PREFS_MAX`] preferences.
pub const TOO_MANY_PREFS: &str = "Too many preferences at once.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payloads_round_trip() {
        let marks = MarkRead {
            marks: vec![ReadMark {
                channel_id: vec![1; 16],
                seq: 42,
            }],
        };
        assert_eq!(
            MarkRead::decode(marks.encode_to_vec().as_slice()).unwrap(),
            marks
        );
        let prefs = NotificationPrefs {
            prefs: vec![NotificationPref {
                scope_kind: ScopeKind::Channel.into(),
                scope_id: vec![2; 16],
                muted: true,
                muted_until_ms: 0,
            }],
        };
        assert_eq!(
            NotificationPrefs::decode(prefs.encode_to_vec().as_slice()).unwrap(),
            prefs
        );
    }
}
