//! Settings → Security activity (slices 3.5 and 3.7; the sample's page): what happened to the
//! person's account in the last 90 days, newest first, a page at a time (the audit log's
//! store, `audit.fetch_audit_events` with the person's own scope): sign-ins, failed sign-ins
//! (grouped: "3 failed sign-ins"), sign-in method changes, new devices, ended sessions and data
//! requests, each with when, which device and where (the city, from DB-IP Lite). A filter
//! shows one kind.

use std::sync::Arc;

use kizuna_client_core::backend::audit::{AuditScope, SecurityKind, actions};
use kizuna_client_core::backend::{AuditEntry, AuditEntryId};
use kizuna_client_engine::{Engine, Topic};

use super::{Loading, words};
use crate::ViewModel;
use crate::channel::Calendar;

/// What the security page reads beyond the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct SecurityArgs {
    /// The wall clock's minute, as Unix ms ("Today at 08:12" changes with the day).
    pub now_ms: i64,
    pub calendar: Arc<Calendar>,
}

/// One entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityRow {
    pub id: AuditEntryId,
    pub kind: Option<SecurityKind>,
    /// "Signed in", "3 failed sign-ins", "Passkey added".
    pub what: String,
    /// "Today at 08:12", "Yesterday at 23:41", "28 November at 10:15".
    pub when: String,
    /// "MacBook Pro" ([`words::UNKNOWN_DEVICE`] when not said).
    pub device: String,
    /// "Lagos, Nigeria"; empty when unknown.
    pub place: String,
    /// "Signed in, Today at 08:12, MacBook Pro, Lagos, Nigeria".
    pub label: String,
    /// Its "This wasn't me" button's name.
    pub not_me_label: String,
    /// The advice dialog's first line: "“Signed in” on MacBook Pro in Lagos, Nigeria, Today at
    /// 08:12."
    pub summary: String,
}

/// The security activity page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityModel {
    pub state: Loading,
    /// The kind shown (`None`: every kind), as the log was last asked for.
    pub filter: Option<SecurityKind>,
    pub rows: Vec<SecurityRow>,
    /// An older page can be asked for.
    pub more: bool,
    /// A page failed: the server's words.
    pub error: Option<String>,
    /// The log shown is the person's own (not a workspace's, nor none yet).
    pub shown: bool,
}

impl ViewModel for SecurityModel {
    type Args = SecurityArgs;

    fn topics(_: &Engine, _: &Self::Args) -> Vec<Topic> {
        vec![Topic::AuditLog]
    }

    fn build(engine: &Engine, args: &Self::Args) -> Self {
        let log = engine.audit_log();
        let mine = log.query().and_then(|q| match &q.scope {
            AuditScope::Mine { kinds } => Some(kinds.first().copied()),
            AuditScope::Workspace(_) => None,
        });
        let rows = if mine.is_some() {
            log.entries()
                .iter()
                .map(|e| row(e, args.now_ms, &args.calendar))
                .collect()
        } else {
            Vec::new()
        };
        let state = if mine.is_some() && log.loaded() {
            Loading::Ready
        } else if log.error().is_some() && !log.fetching() {
            Loading::Failed
        } else {
            Loading::Loading
        };
        Self {
            state,
            filter: mine.flatten(),
            rows,
            more: mine.is_some() && log.more(),
            error: log.error().map(str::to_owned),
            shown: mine.is_some(),
        }
    }
}

/// What the filter offers: every kind, then each kind alone.
#[must_use]
pub fn filters() -> Vec<(Option<SecurityKind>, &'static str)> {
    std::iter::once((None, words::ALL_ACTIVITY))
        .chain(SecurityKind::ALL.into_iter().map(|k| (Some(k), plural(k))))
        .collect()
}

/// A kind as the filter names it ("Failed sign-ins").
#[must_use]
pub const fn plural(kind: SecurityKind) -> &'static str {
    match kind {
        SecurityKind::SignIn => "Sign-ins",
        SecurityKind::FailedSignIn => "Failed sign-ins",
        SecurityKind::MethodChange => "Sign-in method changes",
        SecurityKind::NewDevice => "New devices",
        SecurityKind::EndedSession => "Ended sessions",
        SecurityKind::DataRequest => "Data requests",
    }
}

/// What an entry says happened.
#[must_use]
pub fn what(entry: &AuditEntry) -> String {
    let count = entry.count.max(1);
    let fixed = match entry.action.as_str() {
        actions::SIGNED_IN => "Signed in",
        actions::SIGNED_IN_NEW_DEVICE => "New device signed in",
        actions::SIGN_IN_FAILED if count == 1 => "1 failed sign-in",
        actions::SIGN_IN_FAILED => return format!("{count} failed sign-ins"),
        actions::PASSWORD_CHANGED => "Password changed",
        actions::PASSKEY_ADDED => "Passkey added",
        actions::PASSKEY_REMOVED => "Passkey removed",
        actions::TWO_STEP_ADDED => "Two-step verification turned on",
        actions::TWO_STEP_REMOVED => "Two-step verification turned off",
        actions::SESSION_ENDED => "Session ended",
        actions::EXPORT_REQUESTED => "Data export asked for",
        actions::EXPORT_DOWNLOADED => "Data export downloaded",
        actions::ERASURE_REQUESTED => "Account deletion asked for",
        actions::ERASURE_CANCELLED => "Account deletion undone",
        actions::ERASURE_REFUSED => "Account deletion refused",
        actions::ACCOUNT_ERASED => "Account deleted",
        _ => match entry.kind {
            Some(SecurityKind::SignIn) => "Signed in",
            Some(SecurityKind::FailedSignIn) => "Failed sign-in",
            Some(SecurityKind::MethodChange) => "Sign-in method changed",
            Some(SecurityKind::NewDevice) => "New device signed in",
            Some(SecurityKind::EndedSession) => "Session ended",
            Some(SecurityKind::DataRequest) => "Data request",
            None => "Account activity",
        },
    };
    fixed.to_owned()
}

/// "Today at 08:12", "Yesterday at 23:41", "Monday at 09:30", "28 November at 10:15".
#[must_use]
pub fn when(at_ms: i64, now_ms: i64, calendar: &Calendar) -> String {
    let at = calendar.zone.local(at_ms);
    let today = calendar.day(now_ms);
    format!(
        "{} at {}",
        calendar.words.day_label(at.day, today),
        calendar.words.time(at.minute)
    )
}

fn row(entry: &AuditEntry, now_ms: i64, calendar: &Calendar) -> SecurityRow {
    let what = what(entry);
    let when = when(entry.occurred_at_ms, now_ms, calendar);
    let device = if entry.device.trim().is_empty() {
        words::UNKNOWN_DEVICE.to_owned()
    } else {
        entry.device.clone()
    };
    let mut parts = vec![what.clone(), when.clone(), device.clone()];
    if !entry.place.is_empty() {
        parts.push(entry.place.clone());
    }
    let summary = if entry.place.is_empty() {
        format!("\u{201c}{what}\u{201d} on {device}, {when}.")
    } else {
        format!(
            "\u{201c}{what}\u{201d} on {device} in {}, {when}.",
            entry.place
        )
    };
    SecurityRow {
        id: entry.id,
        kind: entry.kind,
        not_me_label: format!("{}: {what}, {when}", words::NOT_ME),
        label: parts.join(", "),
        summary,
        place: entry.place.clone(),
        what,
        when,
        device,
    }
}
