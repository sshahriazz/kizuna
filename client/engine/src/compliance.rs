//! The audit log and data-subject requests (C25; slices 3.5, 10.5, 14.1
//! and 14.2): the person's security activity and a workspace's audit log
//! (`kizuna-client-store`'s `AuditLog`), their exports and account
//! deletion (`DataRequests`), and each export's download. The intents,
//! and what the backend's answers and pushes do to the stores.
//!
//! **One log shows at a time**, a page at a time by the server's cursor:
//! another log or other filters start over, and entries pushed while it
//! shows go in their place. Exporting the log (a CSV) pages through its
//! own pages ([`ComplianceIntent::FetchAuditExport`]), answered to the one
//! exporting and never kept: nothing holds the whole log.
//!
//! **Bytes never pass through the engine.** A ready export's archive is
//! the host's to stream into the file the person chose
//! ([`crate::Effect::DownloadExport`]); it says how that ended
//! ([`ComplianceIntent::ExportDownloaded`]). The simulation has no
//! download endpoint, so downloading there is refused in the server's
//! words for an export that can't be had now.

use kizuna_client_core::backend::audit::{
    AuditQuery, AuditScope, SecurityKind, WorkspaceLogFilter, limits as audit_limits,
};
use kizuna_client_core::backend::compliance::{
    ExportFailure, NOT_AVAILABLE, check_confirm, limits,
};
use kizuna_client_core::backend::{
    BackendError, CommandId, DataRequestId, Moment, Push, Refusal, Reply,
};
use kizuna_client_store::{AuditLog, DataRequests};

use crate::{Effect, Engine, Outcome, Topic, requests};

/// What the person (or the host) wants of the audit log and their data
/// requests (C25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComplianceIntent {
    /// The person's own security activity of `kinds` (none: every kind)
    /// from the last 90 days, newest first; shown until closed, and fetched
    /// again on every signed-in connection not resumed meanwhile.
    FetchSecurityActivity { kinds: Vec<SecurityKind> },
    /// A workspace's audit log by who, what and when (needs View audit
    /// log there): the filters checked as the server checks them first
    /// ([`Outcome::Refused`] if one breaks a rule), then shown as above.
    FetchAuditLog { filter: WorkspaceLogFilter },
    /// The next page of the log shown; unchanged if there is no more.
    FetchMoreAudit,
    /// A page of a workspace's log for an export (a CSV made on the
    /// device): `query`, checked as the server checks it, sent at
    /// [`audit_limits::AUDIT_PAGE_MAX`] a page. Its answer is the
    /// exporter's alone (the reply's page): the log shown is untouched.
    FetchAuditExport { query: AuditQuery },
    /// The log no longer shows: forgotten.
    CloseAuditLog,
    /// The person's requests (Privacy), newest first; from then on fetched
    /// again on every signed-in connection not resumed.
    FetchDataRequests,
    /// Ask for an export of their data (the one being prepared, if any):
    /// the requests have it once answered.
    RequestDataExport,
    /// Delete the account when the grace period ends: `confirm`, what the
    /// person typed, checked first ([`Outcome::Refused`] unless it is the
    /// contract's words). The server says if workspaces they own need a
    /// new owner first.
    RequestAccountErasure { confirm: String },
    /// Undo the scheduled deletion.
    CancelAccountErasure,
    /// Download ready export `request` into `into` (the host's handle: the
    /// file the person chose). `now_ms`: the wall time, to tell an expired
    /// one. Refused unless it is ready and a download of it isn't under
    /// way already; then the host streams it ([`Effect::DownloadExport`]).
    DownloadExport {
        request: DataRequestId,
        into: String,
        now_ms: i64,
    },
    /// The host's download of `request` has `received` bytes so far.
    /// Said every so often (a few times a second at most): each one that
    /// is further along redraws the page.
    ExportProgress {
        request: DataRequestId,
        received: u64,
    },
    /// The host's download of `request` ended: the bytes written, or why
    /// not. One the server says isn't there has its list asked for again.
    ExportDownloaded {
        request: DataRequestId,
        result: Result<u64, ExportFailure>,
    },
}

/// The audit log and data requests stores.
#[derive(Debug, Default)]
pub(crate) struct Compliance {
    log: AuditLog,
    requests: DataRequests,
}

/// Checked here and refused: `why`, the contract's words.
fn refused(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.to_owned()))
}

impl Engine {
    /// The audit log shown ([`Topic::AuditLog`]).
    #[must_use]
    pub fn audit_log(&self) -> &AuditLog {
        &self.compliance.log
    }

    /// The person's data requests and their downloads
    /// ([`Topic::DataRequests`]).
    #[must_use]
    pub fn data_requests(&self) -> &DataRequests {
        &self.compliance.requests
    }

    /// [`crate::Intent::Compliance`].
    pub(crate) fn compliance(&mut self, intent: ComplianceIntent, now: Moment) -> Outcome {
        use ComplianceIntent as I;
        match intent {
            I::FetchSecurityActivity { kinds } => self.fetch_audit(&AuditQuery::mine(kinds), now),
            I::FetchAuditLog { filter } => match filter.check() {
                Ok(()) => self.fetch_audit(&AuditQuery::workspace(filter), now),
                Err(why) => refused(why),
            },
            I::FetchMoreAudit => match self.compliance.log.next_page() {
                Some(query) => self.fetch_audit(&query, now),
                None => Outcome::Unchanged,
            },
            I::FetchAuditExport { query } => match query.check() {
                Ok(()) if matches!(query.scope, AuditScope::Workspace(_)) => {
                    let query = AuditQuery {
                        limit: audit_limits::AUDIT_PAGE_MAX,
                        ..query
                    };
                    Outcome::Sent(self.send(requests::fetch_audit_events(query), now))
                }
                Ok(()) => refused(audit_limits::UNKNOWN_ACTION),
                Err(why) => refused(why),
            },
            I::CloseAuditLog => {
                let shown = self.compliance.log.clear();
                if shown {
                    self.topics.mark(Topic::AuditLog);
                }
                crate::done(shown)
            }
            I::FetchDataRequests => Outcome::Sent(self.fetch_data_requests(now)),
            I::RequestDataExport => self.ask(requests::request_data_export(), now),
            I::RequestAccountErasure { confirm } => match check_confirm(&confirm) {
                Ok(()) => self.ask(requests::request_account_erasure(confirm), now),
                Err(why) => refused(why),
            },
            I::CancelAccountErasure => self.ask(requests::cancel_account_erasure(), now),
            I::DownloadExport {
                request,
                into,
                now_ms,
            } => self.download_export(request, into, now_ms),
            I::ExportProgress { request, received } => {
                let news = self
                    .compliance
                    .requests
                    .download_progress(request, received);
                if news {
                    self.topics.mark(Topic::DataRequests);
                }
                crate::done(news)
            }
            I::ExportDownloaded { request, result } => {
                let ask_again = result.is_err_and(ExportFailure::ask_again);
                let ended = self.compliance.requests.download_finished(request, result);
                if ended {
                    self.topics.mark(Topic::DataRequests);
                    if ask_again {
                        self.fetch_data_requests(now);
                    }
                }
                crate::done(ended)
            }
        }
    }

    /// Sends `audit.fetch_audit_events` for `query`.
    fn fetch_audit(&mut self, query: &AuditQuery, now: Moment) -> Outcome {
        let id = self.send(requests::fetch_audit_events(query.clone()), now);
        if self.compliance.log.asked(id, query) {
            self.topics.mark(Topic::AuditLog);
        }
        Outcome::Sent(id)
    }

    /// Sends `compliance.fetch_data_requests`; its id.
    fn fetch_data_requests(&mut self, now: Moment) -> CommandId {
        let id = self.send(requests::fetch_data_requests(), now);
        if self.compliance.requests.asked(id) {
            self.topics.mark(Topic::DataRequests);
        }
        id
    }

    /// [`ComplianceIntent::DownloadExport`]: a server's endpoint, someone
    /// signed in, an export ready until after `now_ms`.
    fn download_export(&mut self, request: DataRequestId, into: String, now_ms: i64) -> Outcome {
        if !self.live {
            return refused(limits::CANT_EXPORT_NOW);
        }
        if self.account.is_none() {
            return Outcome::Refused(Refusal::NotSignedIn);
        }
        let Some(size_bytes) = self
            .compliance
            .requests
            .get(request)
            .filter(|r| r.downloadable(now_ms))
            .map(|r| r.size_bytes)
        else {
            return refused(NOT_AVAILABLE);
        };
        if !self.compliance.requests.download_started(request) {
            return Outcome::Unchanged;
        }
        self.topics.mark(Topic::DataRequests);
        self.effects.push(Effect::DownloadExport {
            request,
            into,
            size_bytes,
        });
        Outcome::Done
    }

    /// Command `id`'s answer, for the audit log and data requests stores.
    pub(crate) fn compliance_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) {
        if self.compliance.log.replied(id, result) {
            self.topics.mark(Topic::AuditLog);
        }
        if self.compliance.requests.replied(id, result) {
            self.topics.mark(Topic::DataRequests);
        }
    }

    /// What the server pushed, for the audit log and data requests stores.
    pub(crate) fn compliance_pushed(&mut self, push: &Push) {
        if self.compliance.log.pushed(push) {
            self.topics.mark(Topic::AuditLog);
        }
        if self.compliance.requests.pushed(push) {
            self.topics.mark(Topic::DataRequests);
        }
    }

    /// A signed-in connection opened: the log shown starts from its first
    /// page again (the server watches it again for that), and the
    /// requests, once asked for, are fetched again.
    pub(crate) fn compliance_welcomed(&mut self, now: Moment) {
        if let Some(query) = self.compliance.log.first_page() {
            self.fetch_audit(&query, now);
        }
        if self.compliance.requests.wanted() {
            self.fetch_data_requests(now);
        }
    }

    /// Forgets the log and the requests, stopping downloads under way
    /// (someone else, or nobody, is signed in).
    pub(crate) fn forget_compliance(&mut self) {
        if self.compliance.log.clear() {
            self.topics.mark(Topic::AuditLog);
        }
        let (known, running) = self.compliance.requests.clear();
        for request in running {
            self.effects.push(Effect::StopExport { request });
        }
        if known {
            self.topics.mark(Topic::DataRequests);
        }
    }
}
