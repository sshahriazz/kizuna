//! The rail's order (slice 4.4, `directory.reorder_workspaces`): the
//! person's own order of their workspaces, kept by directory and synced to
//! their other devices (the gateway pushes `directory.workspaces_reordered`
//! when it changed).

use std::collections::HashSet;

use kizuna_contract_directory as contract;
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, unavailable};

impl Workspaces {
    /// Puts `principal`'s workspaces in the asked order; their whole order
    /// now, and whether it changed.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, too many, or one named twice;
    /// `Unavailable` when directory fails.
    pub async fn reorder(
        &self,
        principal: Uuid,
        asked: &contract::ReorderWorkspaces,
    ) -> Result<(contract::WorkspaceOrder, bool), Error> {
        if asked.workspace_ids.len() > contract::REORDER_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_WORKSPACES.into()));
        }
        let mut seen = HashSet::with_capacity(asked.workspace_ids.len());
        let wanted = asked
            .workspace_ids
            .iter()
            .map(|raw| {
                let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
                if seen.insert(id) {
                    Ok(id)
                } else {
                    Err(Error::Invalid(contract::NAMED_TWICE.into()))
                }
            })
            .collect::<Result<Vec<Uuid>, Error>>()?;
        let (order, changed) = self
            .directory
            .reorder(principal, &wanted)
            .await
            .map_err(unavailable)?;
        Ok((
            contract::WorkspaceOrder {
                workspace_ids: order.iter().map(|id| id.as_bytes().to_vec()).collect(),
            },
            changed,
        ))
    }
}
