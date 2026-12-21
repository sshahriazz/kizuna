//! The audit log as shown (C25; slices 3.5 and 10.5; the catalog's
//! `AuditEntry`): one log at a time, the person's own security activity
//! (Settings → Security) or a workspace's log (its admins, filtered),
//! newest first, a page at a time by the server's cursor, with how many
//! there are in all (counted up to the contract's cap: "10,000+").
//!
//! - Fetched (`audit.fetch_audit_events`) when shown; another log or
//!   other filters start over, and a fetch still on its way is
//!   superseded. Only the server's pages shown are held: an export of
//!   the log asks for its own pages, never kept here.
//! - An entry pushed (`audit.event_recorded`) goes in its place when it
//!   belongs in what is shown (the query admits it), each once. A
//!   workspace's entry doesn't say which workspace: the server pushes
//!   those of the log this connection last read, so until the first page
//!   of a log is in, its pushes are left to that page.
//! - Shown again on every signed-in connection not resumed: its first page
//!   is fetched again (which also has the server watch it again).
//! - Closed, or signing out or in, forgets it.

use std::collections::BTreeSet;

use kizuna_client_core::backend::audit::{AuditPage, AuditQuery, limits};
use kizuna_client_core::backend::{
    AuditEntry, AuditEntryId, AuditReply, BackendError, CommandId, CompliancePush, Push, Reply,
};

/// The audit log store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditLog {
    /// What shows: the first page's query (`None`: nothing).
    query: Option<AuditQuery>,
    /// Newest first.
    entries: Vec<AuditEntry>,
    more: bool,
    total: u32,
    loaded: bool,
    /// The fetch on its way, if any, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    /// The last fetch failed (the entries are as they were before).
    error: Option<String>,
}

impl AuditLog {
    /// The log shown and its filters (its first page), if one shows.
    #[must_use]
    pub fn query(&self) -> Option<&AuditQuery> {
        self.query.as_ref()
    }

    /// The entries loaded, newest first.
    #[must_use]
    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }

    /// There are older entries than those loaded.
    #[must_use]
    pub fn more(&self) -> bool {
        self.more
    }

    /// How many entries the log has in all, up to the contract's cap.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.total
    }

    /// The total reached the cap: there may be more ("10,000+").
    #[must_use]
    pub fn total_capped(&self) -> bool {
        self.total >= limits::AUDIT_TOTAL_CAP
    }

    /// The server has answered a fetch of this log since it was asked for.
    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// A fetch is on its way.
    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    /// Why the last fetch failed, if it did.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The first page of what shows (fetched again on reconnecting).
    #[must_use]
    pub fn first_page(&self) -> Option<AuditQuery> {
        self.query.clone()
    }

    /// The next page's query, if there is one and no fetch is on its way.
    #[must_use]
    pub fn next_page(&self) -> Option<AuditQuery> {
        if !self.more || self.fetching.is_some() {
            return None;
        }
        Some(self.query.as_ref()?.next(self.entries.last()?))
    }

    /// Fetch `id` of `query` went; true if anything shown changed (loading
    /// shows, or another log or other filters start over).
    pub fn asked(&mut self, id: CommandId, query: &AuditQuery) -> bool {
        let first = AuditQuery {
            before: None,
            ..query.clone()
        };
        let restart = self.query.as_ref() != Some(&first);
        if restart {
            *self = Self {
                query: Some(first),
                ..Self::default()
            };
        }
        let loading = self
            .fetching
            .replace((id, query.before.is_some()))
            .is_none();
        restart || loading
    }

    /// The server's answer to command `id`; true if it was this log's.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let Some((asked, next_page)) = self.fetching else {
            return false;
        };
        if asked != id {
            return false;
        }
        self.fetching = None;
        match result {
            Ok(Reply::Audit(AuditReply::Events(page))) => self.add(page, next_page),
            Err(e) => self.error = Some(e.message().to_owned()),
            Ok(_) => {}
        }
        true
    }

    /// A page in: the first replaces what was loaded; the next goes after
    /// it (each entry once).
    fn add(&mut self, page: &AuditPage, next_page: bool) {
        if !next_page {
            self.entries.clear();
        }
        let have: BTreeSet<AuditEntryId> = self.entries.iter().map(|e| e.id).collect();
        self.entries.extend(
            page.entries
                .iter()
                .filter(|e| !have.contains(&e.id))
                .cloned(),
        );
        self.more = page.more;
        self.total = page.total;
        self.loaded = true;
        self.error = None;
    }

    /// What the server pushed; true if the log shown changed.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::Compliance(CompliancePush::AuditRecorded(entry)) = push else {
            return false;
        };
        let admitted = self.query.as_ref().is_some_and(|q| q.admits(entry));
        if !self.loaded || !admitted || self.entries.iter().any(|e| e.id == entry.id) {
            return false;
        }
        let key = (entry.occurred_at_ms, entry.id);
        let at = self
            .entries
            .iter()
            .position(|e| (e.occurred_at_ms, e.id) < key)
            .unwrap_or(self.entries.len());
        // Older than every entry loaded, with more to load: the next page
        // brings it.
        if at < self.entries.len() || !self.more {
            self.entries.insert(at, (**entry).clone());
        }
        if self.total < limits::AUDIT_TOTAL_CAP {
            self.total += 1;
        }
        true
    }

    /// Forgets it (closed, signed out, or someone else signed in); true if
    /// a log showed.
    pub fn clear(&mut self) -> bool {
        let shown = self.query.is_some();
        *self = Self::default();
        shown
    }
}

#[cfg(test)]
mod tests;
