//! Data-subject requests' commands and replies (C25; slices 14.1 and
//! 14.2): an export of the person's data, their requests, and deleting
//! their account or undoing it. The export's archive comes down over HTTP,
//! not here (`compliance::export_path`).

use super::{Command, Reply};
use crate::backend::compliance::DataRequest;

/// What the app asks compliance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComplianceCommand {
    /// An export of the person's data (`compliance.request_data_export`):
    /// the one being prepared, if any, else a new one.
    RequestDataExport,
    /// The person's requests, newest first
    /// (`compliance.fetch_data_requests`; at most
    /// [`REQUESTS_MAX`](crate::backend::compliance::limits::REQUESTS_MAX)).
    FetchDataRequests,
    /// Delete the account once its grace period ends
    /// (`compliance.request_account_erasure`): `confirm` must be the
    /// contract's words ([`check_confirm`](crate::backend::compliance::check_confirm));
    /// the one scheduled, if any, else a new one. Refused while the person
    /// owns a workspace someone else is in.
    RequestAccountErasure { confirm: String },
    /// Undo it during the grace period
    /// (`compliance.cancel_account_erasure`); undone already: the same
    /// answer.
    CancelAccountErasure,
}

/// Compliance's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComplianceReply {
    /// The request asked for, scheduled or undone
    /// ([`ComplianceCommand::RequestDataExport`],
    /// `RequestAccountErasure`, `CancelAccountErasure`).
    Request(DataRequest),
    /// [`ComplianceCommand::FetchDataRequests`]'s, newest first.
    Requests(Vec<DataRequest>),
}

impl From<ComplianceCommand> for Command {
    fn from(command: ComplianceCommand) -> Self {
        Self::Compliance(command)
    }
}

impl From<ComplianceReply> for Reply {
    fn from(reply: ComplianceReply) -> Self {
        Self::Compliance(reply)
    }
}
