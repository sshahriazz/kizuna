//! The audit log's and compliance's wire names (C25), for
//! [`command_name`](crate::command_name).

use kizuna_client_core::backend::{AuditCommand, ComplianceCommand};
use kizuna_contract_audit as audit;
use kizuna_contract_compliance as compliance;

pub(crate) fn audit_name(command: &AuditCommand) -> &'static str {
    match command {
        AuditCommand::FetchAuditEvents(_) => audit::FETCH_AUDIT_EVENTS,
    }
}

pub(crate) fn compliance_name(command: &ComplianceCommand) -> &'static str {
    use ComplianceCommand as C;
    match command {
        C::RequestDataExport => compliance::REQUEST_DATA_EXPORT,
        C::FetchDataRequests => compliance::FETCH_DATA_REQUESTS,
        C::RequestAccountErasure { .. } => compliance::REQUEST_ACCOUNT_ERASURE,
        C::CancelAccountErasure => compliance::CANCEL_ACCOUNT_ERASURE,
    }
}
