//! The audit log's command and reply (C25; slices 3.5 and 10.5): a page
//! of the person's own security activity, or of a workspace's log.

use super::{Command, Reply};
use crate::backend::audit::{AuditPage, AuditQuery};

/// What the app asks the audit log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditCommand {
    /// A page of the person's own activity or a workspace's log
    /// (`audit.fetch_audit_events`; a workspace's needs View audit log).
    /// Check it with [`AuditQuery::check`] first. Reading a workspace's
    /// log also opens its live entries on this connection; reading one's
    /// own closes them.
    FetchAuditEvents(AuditQuery),
}

/// The audit log's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditReply {
    /// [`AuditCommand::FetchAuditEvents`]'s page.
    Events(AuditPage),
}

impl From<AuditCommand> for Command {
    fn from(command: AuditCommand) -> Self {
        Self::Audit(command)
    }
}

impl From<AuditReply> for Reply {
    fn from(reply: AuditReply) -> Self {
        Self::Audit(reply)
    }
}
