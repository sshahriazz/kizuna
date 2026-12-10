//! Data-subject requests on the wire (C25; slices 14.1 and 14.2): asking
//! for an export, the person's requests, deleting the account and undoing
//! it, and a request pushed when it changes. A request of a kind or
//! status this build doesn't know is not understood as an answer, and
//! left out of a list or a push (a newer server's).

use kizuna_client_core::backend::compliance::{DataRequest, DataRequestKind, DataRequestStatus};
use kizuna_client_core::backend::{
    ComplianceCommand, CompliancePush, ComplianceReply, IdError, Push,
};
use kizuna_contract_compliance as compliance;
use kizuna_contract_envelope::{Any, Message as _};

use super::ids::id;
use super::{Fault, Request, decode};

pub(super) fn request(command: &ComplianceCommand) -> Request {
    match command {
        ComplianceCommand::RequestDataExport => Request::new(
            compliance::REQUEST_DATA_EXPORT,
            &compliance::RequestDataExport {},
        ),
        ComplianceCommand::FetchDataRequests => Request::new(
            compliance::FETCH_DATA_REQUESTS,
            &compliance::FetchDataRequests {},
        ),
        ComplianceCommand::RequestAccountErasure { confirm } => Request::new(
            compliance::REQUEST_ACCOUNT_ERASURE,
            &compliance::RequestAccountErasure {
                confirm: confirm.clone(),
            },
        ),
        ComplianceCommand::CancelAccountErasure => Request::new(
            compliance::CANCEL_ACCOUNT_ERASURE,
            &compliance::CancelAccountErasure {},
        ),
    }
}

pub(super) fn reply(command: &ComplianceCommand, any: &Any) -> Result<ComplianceReply, Fault> {
    Ok(match command {
        ComplianceCommand::RequestDataExport
        | ComplianceCommand::RequestAccountErasure { .. }
        | ComplianceCommand::CancelAccountErasure => {
            let one = decode(any, compliance::DATA_REQUEST_TYPE)?;
            ComplianceReply::Request(data_request(one)?.ok_or(Fault::NotUnderstood)?)
        }
        ComplianceCommand::FetchDataRequests => {
            let all: compliance::DataRequests = decode(any, compliance::DATA_REQUESTS_TYPE)?;
            let mut requests = Vec::with_capacity(all.requests.len());
            for r in all.requests {
                requests.extend(data_request(r)?);
            }
            ComplianceReply::Requests(requests)
        }
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    if kind != compliance::DATA_REQUEST_UPDATED {
        return Ok(None);
    }
    let updated = compliance::DataRequest::decode(payload)
        .ok()
        .map(data_request)
        .transpose()?
        .flatten();
    Ok(updated.map(|r| Push::Compliance(CompliancePush::DataRequestUpdated(r))))
}

/// A request as the app keeps it; `None` for a kind or status this build
/// doesn't know. A time of 0 is none.
fn data_request(r: compliance::DataRequest) -> Result<Option<DataRequest>, IdError> {
    let id = id(&r.id)?;
    let kind = match r.kind() {
        compliance::DataRequestKind::Export => DataRequestKind::Export,
        compliance::DataRequestKind::Erasure => DataRequestKind::Erasure,
        compliance::DataRequestKind::Unspecified => return Ok(None),
    };
    let status = match r.status() {
        compliance::DataRequestStatus::Preparing => DataRequestStatus::Preparing,
        compliance::DataRequestStatus::Ready => DataRequestStatus::Ready,
        compliance::DataRequestStatus::Failed => DataRequestStatus::Failed,
        compliance::DataRequestStatus::Expired => DataRequestStatus::Expired,
        compliance::DataRequestStatus::Scheduled => DataRequestStatus::Scheduled,
        compliance::DataRequestStatus::Cancelled => DataRequestStatus::Cancelled,
        compliance::DataRequestStatus::Completed => DataRequestStatus::Completed,
        compliance::DataRequestStatus::Unspecified => return Ok(None),
    };
    let at = |ms: i64| (ms > 0).then_some(ms);
    Ok(Some(DataRequest {
        id,
        kind,
        status,
        requested_at_ms: r.requested_at_ms,
        due_at_ms: r.due_at_ms,
        grace_ends_at_ms: at(r.grace_ends_at_ms),
        completed_at_ms: at(r.completed_at_ms),
        download_expires_at_ms: at(r.download_expires_at_ms),
        size_bytes: r.size_bytes,
    }))
}
