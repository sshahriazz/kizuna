//! What the live workspace log (follow-up 10.5; [`crate::audit_live`])
//! reads: the chains' heads, the entries written since, and whether a
//! person may still see a workspace's log.

use kizuna_contract_audit as contract;
use kizuna_contract_authz::Capability;
use uuid::Uuid;

use super::audit_log::event_of;
use super::{Error, Workspaces, unavailable};

/// The most new entries read at once; past it the rest wait for the
/// viewer's next fetch.
pub const LIVE_BATCH: i64 = 500;

impl Workspaces {
    /// Each audit chain's last place now.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn audit_heads(&self) -> Result<Vec<(i16, i64)>, Error> {
        self.audit.chain_heads().await.map_err(unavailable)
    }

    /// The entries of `workspaces` written after the heads `after` up to
    /// `upto`, oldest first, as the contract shows them, each with its
    /// workspace; at most [`LIVE_BATCH`].
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn new_audit_entries(
        &self,
        workspaces: &[Uuid],
        after: &[(i16, i64)],
        upto: &[(i16, i64)],
    ) -> Result<Vec<(Uuid, contract::AuditEvent)>, Error> {
        let mut entries = self
            .audit
            .workspace_entries_between(workspaces, after, upto, LIVE_BATCH)
            .await
            .map_err(unavailable)?;
        if entries.len() >= usize::try_from(LIVE_BATCH).unwrap_or(usize::MAX) {
            tracing::warn!(
                read = entries.len(),
                "more new workspace audit entries than one live batch: viewers see the rest when they fetch again"
            );
        }
        entries.sort_by_key(|e| (e.occurred_at_ms, e.id));
        Ok(entries
            .iter()
            .filter_map(|e| Some((e.workspace?, event_of(e))))
            .collect())
    }

    /// Whether `principal` may see `workspace`'s log now
    /// (`view_audit_log`, through the decision cache).
    pub async fn may_view_audit_log(&self, principal: Uuid, workspace: Uuid) -> bool {
        self.may(principal, workspace, Capability::ViewAuditLog)
            .await
    }
}
