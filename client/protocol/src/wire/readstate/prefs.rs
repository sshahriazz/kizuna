//! Notification preferences on the wire: mutes (slice 8.3), levels and
//! the do not disturb schedule (13.3), the email digest (13.4).

use kizuna_client_core::backend::{
    DndSchedule, EmailDigest, IdError, Level, LevelPref, NotificationPref, NotificationPrefs,
    PrefScope,
};
use kizuna_contract_readstate as readstate;

use super::super::Request;
use super::super::ids::id;

/// `readstate.set_notification_prefs`: what is set; the schedule and the
/// digest only if asked.
pub(super) fn set(prefs: &NotificationPrefs) -> Request {
    Request::new(
        readstate::SET_NOTIFICATION_PREFS,
        &readstate::SetNotificationPrefs {
            prefs: prefs
                .mutes
                .iter()
                .map(|m| {
                    let (kind, scope_id) = scope_to_wire(m.scope);
                    readstate::NotificationPref {
                        scope_kind: kind.into(),
                        scope_id,
                        muted: m.muted,
                        muted_until_ms: m.muted_until_ms,
                    }
                })
                .collect(),
            levels: prefs
                .levels
                .iter()
                .map(|l| {
                    let (kind, scope_id) = scope_to_wire(l.scope);
                    readstate::LevelPref {
                        scope_kind: kind.into(),
                        scope_id,
                        level: level_to_wire(l.level).into(),
                    }
                })
                .collect(),
            dnd_schedule: prefs.schedule.as_ref().map(DndSchedule::to_wire),
            email_digest: digest_to_wire(prefs.digest).into(),
        },
    )
}

fn scope_to_wire(scope: PrefScope) -> (readstate::ScopeKind, Vec<u8>) {
    match scope {
        PrefScope::Global => (readstate::ScopeKind::Global, Vec::new()),
        PrefScope::Workspace(w) => (readstate::ScopeKind::Workspace, w.to_wire()),
        PrefScope::Channel(c) => (readstate::ScopeKind::Channel, c.to_wire()),
    }
}

/// A scope as the app keeps it; `None` for one this build doesn't know.
fn scope(kind: readstate::ScopeKind, scope_id: &[u8]) -> Result<Option<PrefScope>, IdError> {
    Ok(match kind {
        readstate::ScopeKind::Global => Some(PrefScope::Global),
        readstate::ScopeKind::Workspace => Some(PrefScope::Workspace(id(scope_id)?)),
        readstate::ScopeKind::Channel => Some(PrefScope::Channel(id(scope_id)?)),
        readstate::ScopeKind::Unspecified => None,
    })
}

fn level_to_wire(level: Level) -> readstate::NotifyLevel {
    match level {
        Level::Default => readstate::NotifyLevel::Default,
        Level::All => readstate::NotifyLevel::All,
        Level::Mentions => readstate::NotifyLevel::Mentions,
        Level::Nothing => readstate::NotifyLevel::Nothing,
    }
}

fn digest_to_wire(digest: Option<EmailDigest>) -> readstate::EmailDigest {
    match digest {
        None => readstate::EmailDigest::Unspecified,
        Some(EmailDigest::Never) => readstate::EmailDigest::Never,
        Some(EmailDigest::Daily) => readstate::EmailDigest::Daily,
        Some(EmailDigest::Weekly) => readstate::EmailDigest::Weekly,
    }
}

/// The preferences as the app keeps them (fetched, set, or pushed); a
/// scope this build doesn't know is left out. A bad id is an error.
pub(super) fn prefs(p: readstate::NotificationPrefs) -> Result<NotificationPrefs, IdError> {
    let mut mutes = Vec::with_capacity(p.prefs.len());
    for m in &p.prefs {
        if let Some(scope) = scope(m.scope_kind(), &m.scope_id)? {
            mutes.push(NotificationPref {
                scope,
                muted: m.muted,
                muted_until_ms: m.muted_until_ms,
            });
        }
    }
    let mut levels = Vec::with_capacity(p.levels.len());
    for l in &p.levels {
        if let Some(scope) = scope(l.scope_kind(), &l.scope_id)? {
            let level = match l.level() {
                readstate::NotifyLevel::Default => Level::Default,
                readstate::NotifyLevel::All => Level::All,
                readstate::NotifyLevel::Mentions => Level::Mentions,
                readstate::NotifyLevel::Nothing => Level::Nothing,
            };
            levels.push(LevelPref { scope, level });
        }
    }
    let digest = match p.email_digest() {
        readstate::EmailDigest::Unspecified => None,
        readstate::EmailDigest::Never => Some(EmailDigest::Never),
        readstate::EmailDigest::Daily => Some(EmailDigest::Daily),
        readstate::EmailDigest::Weekly => Some(EmailDigest::Weekly),
    };
    Ok(NotificationPrefs {
        mutes,
        levels,
        schedule: p.dnd_schedule.map(|s| DndSchedule {
            enabled: s.enabled,
            from_minute: s.from_minute,
            to_minute: s.to_minute,
            days: s.days,
            urgent_bypass: s.urgent_bypass,
            timezone: s.timezone,
        }),
        digest,
    })
}
