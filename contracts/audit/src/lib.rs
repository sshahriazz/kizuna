//! Contract for the audit log as people read it (slice 3.5; docs/03
//! §5.10): the protobuf payloads of `audit.fetch_audit_events` and
//! `audit.event_recorded`, from `proto/kizuna/audit/v1/audit.proto`, and
//! the closed list of actions with the kind each shows as.

/// Generated from `proto/kizuna/audit/v1/audit.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.audit.v1.rs"));
}

pub use generated::{
    AuditEvent, AuditEvents, EventRecorded, FetchAuditEvents, SecurityKind, Source,
};
pub use prost::Message;

/// `Command.type`: [`FetchAuditEvents`] → [`AuditEvents`] (your own).
pub const FETCH_AUDIT_EVENTS: &str = "audit.fetch_audit_events";
/// `Event.type`: [`EventRecorded`].
pub const EVENT_RECORDED: &str = "audit.event_recorded";
/// The `Any` type of an [`AuditEvents`] reply.
pub const AUDIT_EVENTS_TYPE: &str = "type.googleapis.com/kizuna.audit.v1.AuditEvents";

/// The most events one page gives.
pub const AUDIT_PAGE_MAX: u32 = 100;
/// A page when none is asked for.
pub const AUDIT_PAGE_DEFAULT: u32 = 50;
/// Totals are counted up to this ("10,000+" past it).
pub const AUDIT_TOTAL_CAP: u32 = 10_000;
/// Security activity shows this many days.
pub const SECURITY_DAYS: i32 = 90;

/// Signed in on a device seen before.
pub const SIGNED_IN: &str = "auth.signed_in";
/// Signed in on a device not seen before.
pub const SIGNED_IN_NEW_DEVICE: &str = "auth.signed_in_new_device";
/// A failed sign-in at the identity server (detail: the method).
pub const SIGN_IN_FAILED: &str = "auth.sign_in_failed";
/// The password changed at the identity server.
pub const PASSWORD_CHANGED: &str = "auth.password_changed";
/// A passkey added at the identity server.
pub const PASSKEY_ADDED: &str = "auth.passkey_added";
/// A passkey removed at the identity server.
pub const PASSKEY_REMOVED: &str = "auth.passkey_removed";
/// Two-step verification added at the identity server.
pub const TWO_STEP_ADDED: &str = "auth.two_step_added";
/// Two-step verification removed at the identity server.
pub const TWO_STEP_REMOVED: &str = "auth.two_step_removed";
/// A session ended (detail: why).
pub const SESSION_ENDED: &str = "auth.session_ended";

/// An operator ran a durable job again (`kizuna jobs retry`, slice 2.7).
pub const JOB_RETRIED: &str = "ops.job_retried";
/// An operator cancelled a durable job (`kizuna jobs cancel`).
pub const JOB_CANCELLED: &str = "ops.job_cancelled";
/// An operator discarded a durable job (`kizuna jobs discard`).
pub const JOB_DISCARDED: &str = "ops.job_discarded";

/// Operator actions: recorded with the system as actor (target: the job),
/// so they never show in anyone's security activity.
pub const OPS_ACTIONS: [&str; 3] = [JOB_RETRIED, JOB_CANCELLED, JOB_DISCARDED];

/// Every action a person's security activity shows, and the kind it shows
/// as. With [`OPS_ACTIONS`] the list is closed: an action in neither is
/// never written.
pub const ACTIONS: [(&str, SecurityKind); 9] = [
    (SIGNED_IN, SecurityKind::SignIn),
    (SIGNED_IN_NEW_DEVICE, SecurityKind::NewDevice),
    (SIGN_IN_FAILED, SecurityKind::FailedSignIn),
    (PASSWORD_CHANGED, SecurityKind::MethodChange),
    (PASSKEY_ADDED, SecurityKind::MethodChange),
    (PASSKEY_REMOVED, SecurityKind::MethodChange),
    (TWO_STEP_ADDED, SecurityKind::MethodChange),
    (TWO_STEP_REMOVED, SecurityKind::MethodChange),
    (SESSION_ENDED, SecurityKind::EndedSession),
];

/// The kind `action` shows as (`Unspecified` for one not listed).
#[must_use]
pub fn kind_of(action: &str) -> SecurityKind {
    ACTIONS
        .iter()
        .find(|(a, _)| *a == action)
        .map_or(SecurityKind::Unspecified, |(_, k)| *k)
}

/// The actions shown as any of `kinds` (empty: every action).
#[must_use]
pub fn actions_of(kinds: &[SecurityKind]) -> Vec<&'static str> {
    ACTIONS
        .iter()
        .filter(|(_, k)| kinds.is_empty() || kinds.contains(k))
        .map(|(a, _)| *a)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_one_kind_and_filters_find_them() {
        for (action, kind) in ACTIONS {
            assert_eq!(kind_of(action), kind);
            assert!(action.starts_with("auth."));
        }
        assert_eq!(kind_of("auth.unknown"), SecurityKind::Unspecified);
        assert_eq!(actions_of(&[]).len(), ACTIONS.len());
        assert_eq!(
            actions_of(&[SecurityKind::FailedSignIn, SecurityKind::NewDevice]),
            [SIGNED_IN_NEW_DEVICE, SIGN_IN_FAILED]
        );
        assert_eq!(actions_of(&[SecurityKind::MethodChange]).len(), 5);
        for action in OPS_ACTIONS {
            assert!(action.starts_with("ops."));
            assert_eq!(kind_of(action), SecurityKind::Unspecified);
        }
    }
}
