//! Data-subject requests (C25; slices 14.1 and 14.2): an export of the
//! person's data, prepared by the server and downloaded for a week, and
//! deleting their account after a grace period in which it can be undone
//! ([`DataRequest`]). The contract owns each rule and each word
//! ([`limits`]); the confirmation the server checks first is mirrored in
//! [`check_confirm`]. Whether they own workspaces others are in (refused
//! until each is handed over) is the server's to say: this device can't
//! know every member. The export's endpoint and what its failures mean
//! are `export`.
//!
//! Consents, retention policies, legal holds and eDiscovery exports
//! (14.3 to 14.7) have no contract yet: the server doesn't speak them.

mod export;

pub use self::export::{CANT_REACH, CANT_WRITE, ExportFailure, NOT_AVAILABLE, export_path};
use super::{AuditEntry, Id};

/// Limits and the server's words for data-subject requests, for forms to
/// check before sending and to show what the server would.
pub mod limits {
    pub use kizuna_contract_compliance::{
        CANT_ERASE_NOW, CANT_EXPORT_NOW, CONFIRM_FIRST, CONFIRM_WORDS, DUE_DAYS,
        EXPORT_CONTENT_TYPE, EXPORT_DAYS, GRACE_DAYS, NOTHING_TO_UNDO, OWNER_FIRST, REQUESTS_MAX,
        TOO_LATE_TO_UNDO, confirms, owner_first,
    };
}

/// A request's id on the server.
pub type DataRequestId = Id<DataRequest>;

/// One of the person's data-subject requests (the catalog's
/// `DataRequest`): an export of their data, or deleting their account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataRequest {
    pub id: DataRequestId,
    pub kind: DataRequestKind,
    pub status: DataRequestStatus,
    /// Unix milliseconds.
    pub requested_at_ms: i64,
    /// The latest it is done by (the legal month, [`limits::DUE_DAYS`]).
    pub due_at_ms: i64,
    /// An erasure's: when it runs; until then it can be undone.
    pub grace_ends_at_ms: Option<i64>,
    /// When it was ready, done, undone or given up.
    pub completed_at_ms: Option<i64>,
    /// A ready export's: downloadable until then.
    pub download_expires_at_ms: Option<i64>,
    /// A ready export's archive, in bytes (0 otherwise).
    pub size_bytes: u64,
}

/// What a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataRequestKind {
    /// A copy of their data (14.1).
    Export,
    /// Deleting their account (14.2).
    Erasure,
}

/// Where a request is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataRequestStatus {
    /// An export being prepared.
    Preparing,
    /// An export ready to download until `download_expires_at_ms`.
    Ready,
    /// An export that couldn't be prepared: ask again.
    Failed,
    /// An export no longer downloadable: ask again.
    Expired,
    /// An erasure waiting for its grace period to end (then running).
    Scheduled,
    /// An erasure undone.
    Cancelled,
    /// An erasure done.
    Completed,
}

impl DataRequest {
    /// An export ready to download at `now_ms`.
    #[must_use]
    pub fn downloadable(&self, now_ms: i64) -> bool {
        self.kind == DataRequestKind::Export
            && self.status == DataRequestStatus::Ready
            && self
                .download_expires_at_ms
                .is_some_and(|until| until > now_ms)
    }

    /// Still on its way: an export being prepared, an erasure scheduled.
    #[must_use]
    pub fn in_progress(&self) -> bool {
        matches!(
            self.status,
            DataRequestStatus::Preparing | DataRequestStatus::Scheduled
        )
    }

    /// An erasure the person can still undo at `now_ms` (scheduled, its
    /// grace period not over). The server has the last word: one that
    /// began running says it is too late.
    #[must_use]
    pub fn undoable(&self, now_ms: i64) -> bool {
        self.kind == DataRequestKind::Erasure
            && self.status == DataRequestStatus::Scheduled
            && self.grace_ends_at_ms.is_none_or(|end| end > now_ms)
    }
}

/// `typed` confirms deleting the account (the contract's words, case and
/// surrounding spaces aside): the server's first check.
///
/// # Errors
/// [`limits::CONFIRM_FIRST`].
pub fn check_confirm(typed: &str) -> Result<(), &'static str> {
    if limits::confirms(typed) {
        Ok(())
    } else {
        Err(limits::CONFIRM_FIRST)
    }
}

/// What the server pushes about the audit log and data-subject requests
/// (the catalog's compliance store's events, C25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompliancePush {
    /// An entry was written (`audit.event_recorded`): one of the person's
    /// own (to their other sessions; the identity server's to all), or one
    /// of the workspace whose log this connection last read (10.5; the
    /// entry doesn't say which). Boxed: the rest stay small.
    AuditRecorded(Box<AuditEntry>),
    /// One of the person's requests changed
    /// (`compliance.data_request_updated`): an export ready, failed or
    /// expired; an erasure scheduled or undone on another device.
    DataRequestUpdated(DataRequest),
}

#[cfg(test)]
mod tests;
