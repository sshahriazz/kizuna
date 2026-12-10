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
    Alert, AlertKind, AlertSummary, DndSchedule, EmailDigest, FetchNotificationPrefs,
    FetchNotifications, FetchReadStates, InboxCounts, LevelPref, MarkRead, Notification,
    NotificationKind, NotificationPref, NotificationPrefs, Notifications, NotificationsUpdated,
    NotifyLevel, ReadMark, ReadState, ReadStates, ScopeKind, SetNotificationPrefs,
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
/// Minutes in a day: a schedule's times are below it (13.3).
pub const DAY_MINUTES: u32 = 24 * 60;
/// Every day of the week, Monday first (bits 0-6).
pub const ALL_DAYS: u32 = 0b111_1111;
/// The longest time zone name kept.
pub const TIMEZONE_MAX: usize = 64;
/// A schedule's times, days or time zone out of shape (13.3).
pub const BAD_SCHEDULE: &str = "Choose times, days and a time zone from the lists.";
/// A mute or level for a workspace the person isn't in, or a channel they
/// can't see: refused alike (`FORBIDDEN`), so ids can't be probed.
pub const CANT_MUTE: &str = "You can't mute that.";
/// The digest's unsubscribe link, on the server's public address (13.4):
/// `GET` shows a page with one button, `POST` (the button, or a mail
/// client's one-click unsubscribe, RFC 8058) turns the digest off. `t` is
/// the signed token the mail carries.
pub const UNSUBSCRIBE_PATH: &str = "/v1/email/unsubscribe";

/// Whether `s` is a schedule to keep: times within the day, days within
/// the week, and a time zone shaped like an IANA name (or empty). The
/// server checks the name against its time zone database as it keeps it.
///
/// # Errors
/// [`BAD_SCHEDULE`].
pub fn schedule_ok(s: &DndSchedule) -> Result<(), &'static str> {
    let tz_ok = s.timezone.is_empty()
        || (s.timezone.len() <= TIMEZONE_MAX
            && s.timezone
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c))
            && s.timezone
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic()));
    if s.from_minute >= DAY_MINUTES || s.to_minute >= DAY_MINUTES || s.days > ALL_DAYS || !tz_ok {
        return Err(BAD_SCHEDULE);
    }
    Ok(())
}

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
            levels: vec![LevelPref {
                scope_kind: ScopeKind::Global.into(),
                scope_id: Vec::new(),
                level: NotifyLevel::All.into(),
            }],
            dnd_schedule: Some(DndSchedule {
                enabled: true,
                from_minute: 18 * 60,
                to_minute: 9 * 60,
                days: 0b1_1111,
                urgent_bypass: false,
                timezone: "Asia/Taipei".into(),
            }),
            email_digest: EmailDigest::Weekly.into(),
        };
        assert_eq!(
            NotificationPrefs::decode(prefs.encode_to_vec().as_slice()).unwrap(),
            prefs
        );
    }

    #[test]
    fn schedules_keep_to_the_day_and_week() {
        let ok = DndSchedule {
            enabled: true,
            from_minute: 18 * 60,
            to_minute: 9 * 60,
            days: ALL_DAYS,
            urgent_bypass: true,
            timezone: "America/Argentina/Buenos_Aires".into(),
        };
        assert_eq!(schedule_ok(&ok), Ok(()));
        assert_eq!(
            schedule_ok(&DndSchedule {
                timezone: String::new(),
                ..ok.clone()
            }),
            Ok(())
        );
        for bad in [
            DndSchedule {
                from_minute: DAY_MINUTES,
                ..ok.clone()
            },
            DndSchedule {
                to_minute: 5000,
                ..ok.clone()
            },
            DndSchedule {
                days: 0b1000_0000,
                ..ok.clone()
            },
            DndSchedule {
                timezone: "Europe/Lon don".into(),
                ..ok.clone()
            },
            DndSchedule {
                timezone: "x".repeat(65),
                ..ok.clone()
            },
        ] {
            assert_eq!(schedule_ok(&bad), Err(BAD_SCHEDULE), "{bad:?}");
        }
    }
}
