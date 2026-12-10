//! Which page of the audit log to read ([`AuditQuery`]): whose log, the
//! filters and the server's cursor; the server's checks of a workspace's
//! filters, in its order; and whether an entry pushed live belongs on the
//! page.

use super::{AuditEntry, AuditEntryId, SecurityKind, limits};
use crate::backend::{PersonId, WorkspaceId};

/// Whose log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditScope {
    /// The person's own security activity (3.5): of these kinds (none:
    /// every kind), from the last [`limits::SECURITY_DAYS`] days.
    Mine { kinds: Vec<SecurityKind> },
    /// A workspace's log (10.5; needs View audit log there), filtered.
    Workspace(WorkspaceLogFilter),
}

/// A workspace's log, by who, what and when: every filter optional.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLogFilter {
    pub workspace: WorkspaceId,
    /// Done by this person.
    pub actor: Option<PersonId>,
    /// Of these actions ([`limits::WORKSPACE_ACTIONS`]'); none: every one.
    pub actions: Vec<String>,
    /// From this time (Unix ms)…
    pub since_ms: Option<i64>,
    /// …up to this one.
    pub until_ms: Option<i64>,
}

impl WorkspaceLogFilter {
    /// `workspace`'s whole log.
    #[must_use]
    pub fn all(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            actor: None,
            actions: Vec::new(),
            since_ms: None,
            until_ms: None,
        }
    }

    /// The server's checks, in its order: at most
    /// [`limits::ACTIONS_FILTER_MAX`] actions, each one the log records;
    /// a range that ends after it starts.
    ///
    /// # Errors
    /// [`limits::UNKNOWN_ACTION`] or [`limits::BAD_RANGE`].
    pub fn check(&self) -> Result<(), &'static str> {
        if self.actions.len() > limits::ACTIONS_FILTER_MAX
            || !self.actions.iter().all(|a| limits::is_workspace_action(a))
        {
            return Err(limits::UNKNOWN_ACTION);
        }
        if let (Some(since), Some(until)) = (self.since(), self.until())
            && until <= since
        {
            return Err(limits::BAD_RANGE);
        }
        Ok(())
    }

    /// The start the server reads (0 or less: none).
    fn since(&self) -> Option<i64> {
        self.since_ms.filter(|ms| *ms > 0)
    }

    /// The end the server reads (0 or less: none).
    fn until(&self) -> Option<i64> {
        self.until_ms.filter(|ms| *ms > 0)
    }

    /// Whether `entry` (one of this workspace's) passes the filters.
    #[must_use]
    pub fn admits(&self, entry: &AuditEntry) -> bool {
        entry.is_workspace_entry()
            && (self.actions.is_empty() || self.actions.contains(&entry.action))
            && self.actor.is_none_or(|a| entry.actor == Some(a))
            && self.since().is_none_or(|s| entry.occurred_at_ms >= s)
            && self.until().is_none_or(|u| entry.occurred_at_ms < u)
    }
}

/// Where a page starts: older than this entry (the last of the page
/// before). Both halves, always: the server refuses half a cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditCursor {
    pub occurred_at_ms: i64,
    pub id: AuditEntryId,
}

impl AuditCursor {
    /// The page after `entry`.
    #[must_use]
    pub fn after(entry: &AuditEntry) -> Self {
        Self {
            occurred_at_ms: entry.occurred_at_ms,
            id: entry.id,
        }
    }
}

/// A page of the audit log to read (`audit.fetch_audit_events`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditQuery {
    pub scope: AuditScope,
    /// `None`: the newest.
    pub before: Option<AuditCursor>,
    /// 0: the server's default ([`limits::AUDIT_PAGE_DEFAULT`]); at most
    /// [`limits::AUDIT_PAGE_MAX`] are given.
    pub limit: u32,
}

impl AuditQuery {
    /// The first page of `scope`.
    #[must_use]
    pub fn first(scope: AuditScope) -> Self {
        Self {
            scope,
            before: None,
            limit: 0,
        }
    }

    /// The first page of the person's own activity of `kinds` (none:
    /// every kind).
    #[must_use]
    pub fn mine(kinds: Vec<SecurityKind>) -> Self {
        Self::first(AuditScope::Mine { kinds })
    }

    /// The first page of a workspace's log, filtered.
    #[must_use]
    pub fn workspace(filter: WorkspaceLogFilter) -> Self {
        Self::first(AuditScope::Workspace(filter))
    }

    /// The page after `last` (the last entry shown), with the same scope,
    /// filters and size.
    #[must_use]
    pub fn next(&self, last: &AuditEntry) -> Self {
        Self {
            before: Some(AuditCursor::after(last)),
            ..self.clone()
        }
    }

    /// The server's checks (a workspace's filters; security activity's
    /// kinds are this build's own, always known).
    ///
    /// # Errors
    /// [`WorkspaceLogFilter::check`]'s.
    pub fn check(&self) -> Result<(), &'static str> {
        match &self.scope {
            AuditScope::Mine { .. } => Ok(()),
            AuditScope::Workspace(filter) => filter.check(),
        }
    }

    /// Whether `entry`, pushed live (`audit.event_recorded`), belongs in
    /// this log: one of the person's own of the kinds shown, or one of a
    /// workspace's that passes its filters. A workspace's entry doesn't
    /// say which workspace: the server pushes only the one whose log this
    /// connection last read.
    #[must_use]
    pub fn admits(&self, entry: &AuditEntry) -> bool {
        match &self.scope {
            AuditScope::Mine { kinds } => entry
                .kind
                .is_some_and(|k| kinds.is_empty() || kinds.contains(&k)),
            AuditScope::Workspace(filter) => filter.admits(entry),
        }
    }

    /// The workspace whose log it is, if it is one's.
    #[must_use]
    pub fn workspace_of(&self) -> Option<WorkspaceId> {
        match &self.scope {
            AuditScope::Mine { .. } => None,
            AuditScope::Workspace(filter) => Some(filter.workspace),
        }
    }
}
