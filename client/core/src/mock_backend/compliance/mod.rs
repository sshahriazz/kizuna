//! Data-subject requests (C25; slices 14.1 and 14.2) as the server answers
//! them (`apps/kizuna/src/workspaces/export.rs`, `erasure.rs`): one export
//! being prepared at a time, one erasure scheduled at a time, each asked
//! for again answering the same; the confirmation checked first, then the
//! workspaces the person owns with others in them; undoing in the grace
//! period, then the same answer. Each new request, undo and download is in
//! the person's own security activity (`audit`), unannounced, as the
//! server records it. An export is ready only when a test says
//! ([`MockBackend::export_ready`], the server's job), and is read with
//! [`MockBackend::download_export`] (the endpoint).

mod audit;

use kizuna_contract_audit as audit_wire;

use super::MockBackend;
use super::directory::invalid;
use super::messaging::new_id;
use crate::backend::audit::SecurityKind;
use crate::backend::compliance::{
    DataRequestKind, DataRequestStatus, ExportFailure, check_confirm, limits,
};
use crate::backend::{
    ApiError, AuditEntry, ComplianceCommand, CompliancePush, ComplianceReply, DataRequest,
    DataRequestId, ErrorCode, Push, WorkspaceId,
};
use crate::mock::ME_ID;
use crate::time::Moment;

/// A day, in ms.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A ready export's archive: an empty zip (its end record alone), the
/// person's data being the server's to gather.
const ARCHIVE: [u8; 22] = *b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";

/// The audit log and the person's requests, as the server keeps them.
#[derive(Debug, Default)]
pub(super) struct Records {
    /// The person's requests, oldest first.
    requests: Vec<DataRequest>,
    /// The person's own security activity, in the order written.
    own: Vec<AuditEntry>,
    /// Whether `own` has its sign-ins yet (one per device, the first
    /// time it is read or written).
    seeded: bool,
    /// Each workspace's log, in the order written.
    log: Vec<(WorkspaceId, AuditEntry)>,
    /// The workspace whose log this connection last read: its new
    /// entries are pushed here (10.5).
    watching: Option<WorkspaceId>,
}

impl MockBackend {
    /// A compliance command's answer.
    pub(super) fn serve_compliance(
        &mut self,
        command: &ComplianceCommand,
    ) -> Result<ComplianceReply, ApiError> {
        match command {
            ComplianceCommand::RequestDataExport => {
                Ok(ComplianceReply::Request(self.request_export()))
            }
            ComplianceCommand::FetchDataRequests => {
                let max = usize::try_from(limits::REQUESTS_MAX).unwrap_or(usize::MAX);
                Ok(ComplianceReply::Requests(
                    self.records
                        .requests
                        .iter()
                        .rev()
                        .take(max)
                        .cloned()
                        .collect(),
                ))
            }
            ComplianceCommand::RequestAccountErasure { confirm } => {
                self.request_erasure(confirm).map(ComplianceReply::Request)
            }
            ComplianceCommand::CancelAccountErasure => {
                self.cancel_erasure().map(ComplianceReply::Request)
            }
        }
    }

    /// `compliance.request_data_export`: the one being prepared, or a new
    /// one (due in the legal month).
    fn request_export(&mut self) -> DataRequest {
        let preparing = self.records.requests.iter().rev().find(|r| {
            r.kind == DataRequestKind::Export && r.status == DataRequestStatus::Preparing
        });
        if let Some(r) = preparing {
            return r.clone();
        }
        let r = self.new_request(DataRequestKind::Export, DataRequestStatus::Preparing);
        self.record_own(audit_wire::EXPORT_REQUESTED);
        r
    }

    /// `compliance.request_account_erasure`, checked in the server's
    /// order: the words, then the workspaces owned with others in them
    /// (by name). The one scheduled, or a new one.
    fn request_erasure(&mut self, confirm: &str) -> Result<DataRequest, ApiError> {
        check_confirm(confirm).map_err(invalid)?;
        let mut owned: Vec<_> = self
            .workspaces
            .iter()
            .filter(|w| w.owner_id == ME_ID && w.member_count > 1)
            .collect();
        owned.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        if !owned.is_empty() {
            let names: Vec<&str> = owned.iter().map(|w| w.name.as_str()).collect();
            return Err(invalid(&limits::owner_first(&names)));
        }
        let scheduled = self.records.requests.iter().rev().find(|r| {
            r.kind == DataRequestKind::Erasure && r.status == DataRequestStatus::Scheduled
        });
        if let Some(r) = scheduled {
            return Ok(r.clone());
        }
        let r = self.new_request(DataRequestKind::Erasure, DataRequestStatus::Scheduled);
        self.record_own(audit_wire::ERASURE_REQUESTED);
        Ok(r)
    }

    /// `compliance.cancel_account_erasure`: the scheduled one, undone;
    /// undone already, the same; otherwise nothing to undo.
    fn cancel_erasure(&mut self) -> Result<DataRequest, ApiError> {
        let now_ms = self.now_ms;
        let latest = self
            .records
            .requests
            .iter_mut()
            .rev()
            .find(|r| r.kind == DataRequestKind::Erasure);
        let undone = match latest {
            Some(r) if r.status == DataRequestStatus::Scheduled => {
                r.status = DataRequestStatus::Cancelled;
                r.completed_at_ms = Some(now_ms);
                r.clone()
            }
            Some(r) if r.status == DataRequestStatus::Cancelled => return Ok(r.clone()),
            _ => {
                return Err(ApiError::new(ErrorCode::NotFound, limits::NOTHING_TO_UNDO));
            }
        };
        self.record_own(audit_wire::ERASURE_CANCELLED);
        Ok(undone)
    }

    /// A new request of the person's, kept (an erasure runs after its
    /// grace period).
    fn new_request(&mut self, kind: DataRequestKind, status: DataRequestStatus) -> DataRequest {
        let erasure = kind == DataRequestKind::Erasure;
        let r = DataRequest {
            id: new_id(&mut self.rng),
            kind,
            status,
            requested_at_ms: self.now_ms,
            due_at_ms: self.now_ms + limits::DUE_DAYS * DAY_MS,
            grace_ends_at_ms: erasure.then_some(self.now_ms + limits::GRACE_DAYS * DAY_MS),
            completed_at_ms: None,
            download_expires_at_ms: None,
            size_bytes: 0,
        };
        self.records.requests.push(r.clone());
        r
    }

    /// A data request's entry in the person's own activity (no device,
    /// no session; not announced), as `record_own` writes it.
    fn record_own(&mut self, action: &str) {
        let mut entry = AuditEntry::new(new_id(&mut self.rng), self.now_ms, action);
        entry.kind = Some(SecurityKind::DataRequest);
        self.own().push(entry);
    }

    /// Tests (C25): export `request`, being prepared, is ready, as the
    /// server's job leaves it (its archive's size; downloadable for
    /// [`limits::EXPORT_DAYS`]), and the person's sessions hear it at
    /// once. The export; `None` when that isn't one being prepared.
    pub fn export_ready(&mut self, request: DataRequestId) -> Option<DataRequest> {
        let now_ms = self.now_ms;
        let r = self.records.requests.iter_mut().find(|r| {
            r.id == request
                && r.kind == DataRequestKind::Export
                && r.status == DataRequestStatus::Preparing
        })?;
        r.status = DataRequestStatus::Ready;
        r.completed_at_ms = Some(now_ms);
        r.download_expires_at_ms = Some(now_ms + limits::EXPORT_DAYS * DAY_MS);
        r.size_bytes = u64::try_from(ARCHIVE.len()).unwrap_or(u64::MAX);
        let ready = r.clone();
        let push = Push::Compliance(CompliancePush::DataRequestUpdated(ready.clone()));
        self.pushes.push((Moment::ZERO, push));
        Some(ready)
    }

    /// Tests (C25): the export endpoint (`GET`
    /// [`crate::backend::compliance::export_path`]) with the person's
    /// session: a ready
    /// export's archive, the download in their activity first, as the
    /// server records it; anything else isn't available.
    ///
    /// # Errors
    /// [`ExportFailure::NotAvailable`]: not theirs, not ready or expired.
    pub fn download_export(&mut self, request: DataRequestId) -> Result<Vec<u8>, ExportFailure> {
        let now_ms = self.now_ms;
        let ready = self
            .records
            .requests
            .iter()
            .any(|r| r.id == request && r.downloadable(now_ms));
        if !ready {
            return Err(ExportFailure::NotAvailable);
        }
        self.record_own(audit_wire::EXPORT_DOWNLOADED);
        Ok(ARCHIVE.to_vec())
    }
}
