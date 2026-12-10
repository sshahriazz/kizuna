//! The audit log's and data requests' commands (C25), built here and
//! nowhere else in the engine.

use kizuna_client_core::backend::audit::AuditQuery;
use kizuna_client_core::backend::{AuditCommand, Command, ComplianceCommand};

/// `audit.fetch_audit_events`: a page of the person's security activity
/// or of a workspace's log.
pub(crate) fn fetch_audit_events(query: AuditQuery) -> Command {
    Command::Audit(AuditCommand::FetchAuditEvents(query))
}

/// `compliance.fetch_data_requests`.
pub(crate) fn fetch_data_requests() -> Command {
    Command::Compliance(ComplianceCommand::FetchDataRequests)
}

/// `compliance.request_data_export`.
pub(crate) fn request_data_export() -> Command {
    Command::Compliance(ComplianceCommand::RequestDataExport)
}

/// `compliance.request_account_erasure` with the words typed (checked
/// already).
pub(crate) fn request_account_erasure(confirm: String) -> Command {
    Command::Compliance(ComplianceCommand::RequestAccountErasure { confirm })
}

/// `compliance.cancel_account_erasure`.
pub(crate) fn cancel_account_erasure() -> Command {
    Command::Compliance(ComplianceCommand::CancelAccountErasure)
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::audit::SecurityKind;

    use super::*;
    use crate::kinds::{kind, latest};
    use crate::retry::Kind;

    /// The audit log's and data requests' (C25): the reads read only; the
    /// gateway keys none of the three requests, so they never go again by
    /// themselves, though the server answers each asked twice with the
    /// same request (F-C21).
    #[test]
    fn each_audit_and_compliance_command_has_its_kind() {
        let rows = [
            (
                fetch_audit_events(AuditQuery::mine(vec![SecurityKind::SignIn])),
                Kind::ReadOnly,
            ),
            (fetch_data_requests(), Kind::ReadOnly),
            (request_data_export(), Kind::NotRetried),
            (
                request_account_erasure("delete my account".into()),
                Kind::NotRetried,
            ),
            (cancel_account_erasure(), Kind::NotRetried),
        ];
        for (command, want) in rows {
            assert_eq!(kind(&command), want, "{command:?}");
            assert!(latest(&command).is_none(), "{command:?}");
        }
    }
}
