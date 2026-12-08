//! Contract for the audit log as people read it (slice 3.5; docs/03
//! §5.10): the protobuf payloads of `audit.fetch_audit_events` and
//! `audit.event_recorded`, from `proto/kizuna/audit/v1/audit.proto`, and
//! the closed lists of actions: a person's security events with the kind
//! each shows as, and a workspace's admin actions (10.5) with the fields
//! each changes.

/// Generated from `proto/kizuna/audit/v1/audit.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.audit.v1.rs"));
}

pub use generated::{
    AuditEvent, AuditEvents, Change, EventRecorded, FetchAuditEvents, SecurityKind, Source,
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
/// They asked for an export of their data (slice 14.1; detail: the
/// request).
pub const EXPORT_REQUESTED: &str = "privacy.export_requested";
/// They downloaded their data export (detail: the request).
pub const EXPORT_DOWNLOADED: &str = "privacy.export_downloaded";
/// They asked to delete their account (slice 14.2; detail: the request,
/// and when it runs).
pub const ERASURE_REQUESTED: &str = "privacy.erasure_requested";
/// They undid it in the grace period (detail: the request).
pub const ERASURE_CANCELLED: &str = "privacy.erasure_cancelled";
/// Their account was erased (detail: the request and what was done; kept
/// with the audit log's retention as the erasure's evidence).
pub const ACCOUNT_ERASED: &str = "privacy.account_erased";
/// Their erasure was stopped when it came to run: they own a workspace
/// others are in (detail: the request and those workspaces; follow-up of
/// 14.2, owner decision 2026-12-08).
pub const ERASURE_REFUSED: &str = "privacy.erasure_refused";

/// An operator ran a durable job again (`kizuna jobs retry`, slice 2.7).
pub const JOB_RETRIED: &str = "ops.job_retried";
/// An operator cancelled a durable job (`kizuna jobs cancel`).
pub const JOB_CANCELLED: &str = "ops.job_cancelled";
/// An operator discarded a durable job (`kizuna jobs discard`).
pub const JOB_DISCARDED: &str = "ops.job_discarded";

/// An operator sent a dead letter back to its stream (`kizuna dlq
/// replay`, slice 2.5).
pub const DEAD_LETTER_REPLAYED: &str = "ops.dead_letter_replayed";

/// Operator actions: recorded with the system as actor (target: the job,
/// or the event), so they never show in anyone's security activity.
pub const OPS_ACTIONS: [&str; 4] = [
    JOB_RETRIED,
    JOB_CANCELLED,
    JOB_DISCARDED,
    DEAD_LETTER_REPLAYED,
];

/// Every action a person's security activity shows, and the kind it shows
/// as. With [`OPS_ACTIONS`] the list is closed: an action in neither is
/// never written.
pub const ACTIONS: [(&str, SecurityKind); 15] = [
    (SIGNED_IN, SecurityKind::SignIn),
    (SIGNED_IN_NEW_DEVICE, SecurityKind::NewDevice),
    (SIGN_IN_FAILED, SecurityKind::FailedSignIn),
    (PASSWORD_CHANGED, SecurityKind::MethodChange),
    (PASSKEY_ADDED, SecurityKind::MethodChange),
    (PASSKEY_REMOVED, SecurityKind::MethodChange),
    (TWO_STEP_ADDED, SecurityKind::MethodChange),
    (TWO_STEP_REMOVED, SecurityKind::MethodChange),
    (SESSION_ENDED, SecurityKind::EndedSession),
    (EXPORT_REQUESTED, SecurityKind::DataRequest),
    (EXPORT_DOWNLOADED, SecurityKind::DataRequest),
    (ERASURE_REQUESTED, SecurityKind::DataRequest),
    (ERASURE_CANCELLED, SecurityKind::DataRequest),
    (ACCOUNT_ERASED, SecurityKind::DataRequest),
    (ERASURE_REFUSED, SecurityKind::DataRequest),
];

/// A workspace's log without view_audit_log there (or not a member).
pub const NO_AUDIT_LOG: &str =
    "The audit log needs the View audit log permission. Ask a workspace admin.";
/// An action filter that isn't one of [`WORKSPACE_ACTIONS`].
pub const UNKNOWN_ACTION: &str = "That isn't an action the audit log records.";
/// A date range that ends before it starts.
pub const BAD_RANGE: &str = "The range ends before it starts.";
/// The most actions one filter names.
pub const ACTIONS_FILTER_MAX: usize = 32;

/// A role was made (target: the role).
pub const ROLE_CREATED: &str = "role.created";
/// A role's name, colour, hoist or mentionable changed (target: the role).
pub const ROLE_UPDATED: &str = "role.updated";
/// A role was deleted (target: the role; its name as it was).
pub const ROLE_DELETED: &str = "role.deleted";
/// The roles were put in a new order (no target).
pub const ROLES_REORDERED: &str = "role.reordered";
/// A role or a person may now use a capability (target: the role or person).
pub const PERMISSION_GRANTED: &str = "permission.granted";
/// A role or a person no longer may (directly).
pub const PERMISSION_REVOKED: &str = "permission.revoked";
/// The roles a member holds changed (target: the person).
pub const MEMBER_ROLES_CHANGED: &str = "member.roles_changed";
/// A role or person's access to a channel was set (target: the channel).
pub const CHANNEL_ACCESS_SET: &str = "channel.access_set";
/// A role or person's channel access entry was removed (target: the channel).
pub const CHANNEL_ACCESS_REMOVED: &str = "channel.access_removed";
/// A member was muted in a channel (target: the person).
pub const MEMBER_MUTED: &str = "member.muted";
/// A member's mute in a channel ended early (target: the person).
pub const MEMBER_UNMUTED: &str = "member.unmuted";
/// A member was kicked (target: the person).
pub const MEMBER_KICKED: &str = "member.kicked";
/// Someone was banned (target: the person).
pub const MEMBER_BANNED: &str = "member.banned";
/// A ban was lifted (target: the person).
pub const MEMBER_UNBANNED: &str = "member.unbanned";
/// A member was timed out (target: the person).
pub const MEMBER_TIMED_OUT: &str = "member.timed_out";
/// A member's timeout ended early (target: the person).
pub const TIMEOUT_ENDED: &str = "member.timeout_ended";
/// The workspace's settings changed (target: the workspace).
pub const WORKSPACE_UPDATED: &str = "workspace.updated";
/// The owner handed the workspace on (target: the new owner).
pub const OWNERSHIP_TRANSFERRED: &str = "workspace.ownership_transferred";
/// A channel was renamed or its topic changed (target: the channel).
pub const CHANNEL_UPDATED: &str = "channel.updated";
/// A channel's slow mode changed (target: the channel).
pub const SLOW_MODE_CHANGED: &str = "channel.slow_mode_changed";
/// A channel was archived (target: the channel).
pub const CHANNEL_ARCHIVED: &str = "channel.archived";
/// The workspace's automod rules changed (target: the workspace).
pub const AUTOMOD_UPDATED: &str = "automod.updated";
/// Rules screening turned on or off, or its rules channel changed (10.6;
/// target: the workspace).
pub const RULES_SCREENING_UPDATED: &str = "rules_screening.updated";
/// Someone joined (4.8; target: the person; `via`: invite or discover).
pub const MEMBER_JOINED: &str = "member.joined";
/// A server admin hid the community from Discover or showed it again
/// (4.8; target: the workspace).
pub const DISCOVER_HIDDEN: &str = "workspace.discover_hidden";

/// A channel was made (target: the channel).
pub const CHANNEL_CREATED: &str = "channel.created";
/// An invite was made (target: the invite; its code stays out of the log).
pub const INVITE_CREATED: &str = "invite.created";
/// An invite was revoked (target: the invite).
pub const INVITE_REVOKED: &str = "invite.revoked";
/// A moderator deleted someone else's message (target: its author).
pub const MESSAGE_DELETED: &str = "message.deleted";
/// A moderator approved or rejected a held message (10.4; target: its
/// author; `decision`: approved or rejected).
pub const HELD_MESSAGE_REVIEWED: &str = "held_message.reviewed";

/// Every action a workspace's log records (10.5), with the fields its
/// changes may name, in the order they're shown. With [`ACTIONS`] and
/// [`OPS_ACTIONS`] the list is closed.
pub const WORKSPACE_ACTIONS: [(&str, &[&str]); 30] = [
    (ROLE_CREATED, &["name", "colour", "hoist", "mentionable"]),
    (ROLE_UPDATED, &["name", "colour", "hoist", "mentionable"]),
    (ROLE_DELETED, &["name"]),
    (ROLES_REORDERED, &["order"]),
    (PERMISSION_GRANTED, &["capability", "until"]),
    (PERMISSION_REVOKED, &["capability"]),
    (MEMBER_ROLES_CHANGED, &["roles"]),
    (CHANNEL_ACCESS_SET, &["who", "level", "until"]),
    (CHANNEL_ACCESS_REMOVED, &["who", "level"]),
    (MEMBER_MUTED, &["channel", "until"]),
    (MEMBER_UNMUTED, &["channel"]),
    (MEMBER_KICKED, &[]),
    (MEMBER_BANNED, &["delete_messages", "messages_deleted"]),
    (MEMBER_UNBANNED, &[]),
    (MEMBER_TIMED_OUT, &["until"]),
    (TIMEOUT_ENDED, &["until"]),
    (
        WORKSPACE_UPDATED,
        &[
            "name",
            "description",
            "icon_colour",
            "default_channel",
            "default_channels",
            "visibility",
            "category",
            "language",
        ],
    ),
    (OWNERSHIP_TRANSFERRED, &["owner"]),
    (CHANNEL_UPDATED, &["name", "topic"]),
    (SLOW_MODE_CHANGED, &["slowmode_seconds"]),
    (CHANNEL_ARCHIVED, &[]),
    (
        AUTOMOD_UPDATED,
        &[
            "block_links",
            "new_member_minutes",
            "word_filter",
            "word_count",
        ],
    ),
    (RULES_SCREENING_UPDATED, &["enabled", "rules_channel"]),
    (MEMBER_JOINED, &["via"]),
    (DISCOVER_HIDDEN, &["hidden"]),
    (CHANNEL_CREATED, &["name", "kind", "private"]),
    (INVITE_CREATED, &["max_uses", "expires_at"]),
    (INVITE_REVOKED, &[]),
    (MESSAGE_DELETED, &["channel"]),
    (HELD_MESSAGE_REVIEWED, &["channel", "decision"]),
];

/// Whether `action` is one a workspace's log records.
#[must_use]
pub fn is_workspace_action(action: &str) -> bool {
    WORKSPACE_ACTIONS.iter().any(|(a, _)| *a == action)
}

/// The fields `action`'s changes may name (empty for one not listed).
#[must_use]
pub fn fields_of(action: &str) -> &'static [&'static str] {
    WORKSPACE_ACTIONS
        .iter()
        .find(|(a, _)| *a == action)
        .map_or(&[], |(_, f)| f)
}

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
            assert!(action.starts_with("auth.") || action.starts_with("privacy."));
            assert_eq!(
                action.starts_with("privacy."),
                kind == SecurityKind::DataRequest
            );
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

    #[test]
    fn workspace_actions_are_unique_and_apart_from_security_ones() {
        let mut seen = std::collections::HashSet::new();
        for (action, fields) in WORKSPACE_ACTIONS {
            assert!(seen.insert(action), "{action} twice");
            assert!(is_workspace_action(action));
            assert!(action.len() <= 64, "the column holds 64");
            assert_eq!(kind_of(action), SecurityKind::Unspecified);
            assert!(!OPS_ACTIONS.contains(&action));
            assert_eq!(fields_of(action), fields);
            let mut f: Vec<&str> = fields.to_vec();
            f.sort_unstable();
            f.dedup();
            assert_eq!(f.len(), fields.len(), "{action}: a field twice");
        }
        assert!(!is_workspace_action(SIGNED_IN));
        assert!(fields_of("role.unknown").is_empty());
        assert!(WORKSPACE_ACTIONS.len() <= ACTIONS_FILTER_MAX);
    }
}
