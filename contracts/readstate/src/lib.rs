//! Contract for read state (slice 8.3; docs/03 §5.6, ADR 036): the
//! protobuf payloads of the readstate commands and events on the WebSocket
//! gateway, from `proto/kizuna/readstate/v1/readstate.proto` (the op
//! tables are there).

/// Generated from `proto/kizuna/readstate/v1/readstate.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.readstate.v1.rs"));
}

pub use generated::{
    FetchNotificationPrefs, FetchReadStates, MarkRead, NotificationPref, NotificationPrefs,
    ReadMark, ReadState, ReadStates, ScopeKind, SetNotificationPrefs,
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
