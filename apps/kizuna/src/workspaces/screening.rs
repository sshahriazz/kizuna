//! Rules screening (slice 10.6; docs/design/workspace-kinds.md):
//! `access.fetch_rules_screening`, `access.update_rules_screening` and
//! `access.agree_to_rules`.
//!
//! - **Who is asked:** someone joining a workspace that screens (a
//!   community by default; Admins turn it on or off) is asked to agree in
//!   the join's transaction: their row in `access.rules_agreements` and the
//!   `awaiting_rules` relationship. They can look and read; posting,
//!   reacting and opening DMs through that workspace wait (the schema takes
//!   post and react; [`super::dms`] leaves the workspace out). The owner is
//!   never asked. Leaving drops the row: joining again asks again.
//! - **Agreeing** clears the relationship in one transaction; they can
//!   post as soon as access has it (they hear `permissions_changed`).
//! - **The setting:** turning it on asks those who join from then on (not
//!   the members already there); turning it off lets in those still
//!   waiting. The rules are in the chosen channel, else the channel named
//!   "rules" (made by the community template). Changes are in the
//!   workspace's audit log.

use kizuna_contract_access::screening::{self as contract, RulesScreening};
use kizuna_contract_audit as audit;
use kizuna_contract_authz::Capability;
use kizuna_contract_directory::Kind;
use kizuna_module_access::{Change, ScreeningRow, Store};
use kizuna_module_directory::Workspace;
use sqlx::PgConnection;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::invites::workspace_id;
use super::{Affected, Error, MALFORMED, Sanctioned, Workspaces, unavailable};

/// `kind`'s setting when none is stored: a community screens, a team
/// doesn't.
fn default_for(kind: Kind) -> ScreeningRow {
    ScreeningRow {
        enabled: kind == Kind::Community,
        rules_channel: None,
    }
}

fn bytes(id: Option<Uuid>) -> Vec<u8> {
    id.map(|id| id.as_bytes().to_vec()).unwrap_or_default()
}

impl Workspaces {
    /// `w`'s setting: stored, else its kind's default.
    async fn screening_of(&self, w: &Workspace) -> Result<ScreeningRow, Error> {
        Ok(self
            .access
            .store()
            .screening(w.id)
            .await
            .map_err(unavailable)?
            .unwrap_or_else(|| default_for(w.kind)))
    }

    /// Where `workspace`'s rules are: `chosen` while it is a channel there,
    /// else the channel named "rules", else none.
    async fn rules_channel(
        &self,
        workspace: Uuid,
        chosen: Option<Uuid>,
    ) -> Result<Option<Uuid>, Error> {
        if let Some(id) = chosen
            && self
                .conversation
                .channel(id)
                .await
                .map_err(unavailable)?
                .is_some_and(|c| c.workspace_id == workspace)
        {
            return Ok(Some(id));
        }
        Ok(self
            .conversation
            .channels(workspace)
            .await
            .map_err(unavailable)?
            .into_iter()
            .find(|c| c.name == contract::RULES_CHANNEL_NAME)
            .map(|c| c.id))
    }

    /// `row` as `principal` sees it in `workspace`.
    async fn screening_view(
        &self,
        principal: Uuid,
        workspace: Uuid,
        row: ScreeningRow,
    ) -> Result<RulesScreening, Error> {
        let (channel, agreement) = tokio::join!(
            self.rules_channel(workspace, row.rules_channel),
            self.access.store().agreement(workspace, principal),
        );
        let agreement = agreement.map_err(unavailable)?;
        Ok(RulesScreening {
            workspace_id: workspace.as_bytes().to_vec(),
            enabled: row.enabled,
            rules_channel_id: bytes(channel?),
            awaiting: agreement.is_some_and(|a| a.waiting()),
            agreed_at_ms: agreement.and_then(|a| a.agreed_at_ms).unwrap_or(0),
        })
    }

    /// The asked workspace's member `principal`.
    async fn screened_member(&self, principal: Uuid, asked: &[u8]) -> Result<Workspace, Error> {
        let workspace = workspace_id(asked)?;
        self.directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(kizuna_contract_access::NOT_A_MEMBER))
    }

    /// The asked workspace's rules screening, and the caller's standing.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NOT_A_MEMBER`);
    /// `Unavailable` when a module fails.
    pub async fn fetch_rules_screening(
        &self,
        principal: Uuid,
        asked: &contract::FetchRulesScreening,
    ) -> Result<RulesScreening, Error> {
        let w = self.screened_member(principal, &asked.workspace_id).await?;
        let row = self.screening_of(&w).await?;
        self.screening_view(principal, w.id, row).await
    }

    /// Changes what `asked` sets (manage_workspace). Turned off, those
    /// still waiting are let in (`affected`).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, or a rules channel that isn't the
    /// workspace's or that not everyone there sees (`BAD_RULES_CHANNEL`);
    /// `Forbidden` (`NO_SCREENING`) without manage_workspace (a non-member
    /// alike); `Unavailable` when a module fails.
    pub async fn update_rules_screening(
        &self,
        principal: Uuid,
        asked: &contract::UpdateRulesScreening,
    ) -> Result<Sanctioned<RulesScreening>, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        if !self
            .may(principal, workspace, Capability::ManageWorkspace)
            .await
        {
            return Err(Error::Forbidden(contract::NO_SCREENING));
        }
        let w = self.screened_member(principal, &asked.workspace_id).await?;
        let stored = self
            .access
            .store()
            .screening(workspace)
            .await
            .map_err(unavailable)?;
        let before = stored.unwrap_or_else(|| default_for(w.kind));
        let rules_channel = match asked.rules_channel_id.as_deref() {
            None => before.rules_channel,
            Some([]) => None,
            Some(id) => Some(self.everyones_channel(workspace, id).await?),
        };
        let after = ScreeningRow {
            enabled: asked.enabled.unwrap_or(before.enabled),
            rules_channel,
        };
        if after == before && stored.is_some() {
            return Ok(Sanctioned {
                value: self.screening_view(principal, workspace, after).await?,
                changed: false,
                affected: None,
            });
        }
        let names = self
            .conversation
            .names(&[before.rules_channel, after.rules_channel].map(Option::unwrap_or_default))
            .await
            .map_err(unavailable)?;
        let name = |id: Option<Uuid>| {
            id.and_then(|id| names.get(&id).cloned())
                .unwrap_or_default()
        };
        let entry = Logged::new(workspace, principal, audit::RULES_SCREENING_UPDATED)
            .on(audit_log::WORKSPACE, workspace, w.name.clone())
            .changed(
                "enabled",
                audit_log::flag(before.enabled),
                audit_log::flag(after.enabled),
            )
            .changed(
                "rules_channel",
                name(before.rules_channel),
                name(after.rules_channel),
            );
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (_, let_in, changes) = Store::set_screening_in(&mut tx, workspace, after, principal)
            .await
            .map_err(unavailable)?;
        let entry = entry.changes_anything().then_some(&entry);
        self.commit_logged(tx, workspace, &changes, entry).await?;
        tracing::info!(%workspace, by = %principal, enabled = after.enabled, let_in = let_in.len(), "rules screening updated");
        Ok(Sanctioned {
            value: self.screening_view(principal, workspace, after).await?,
            changed: after != before,
            affected: Some(Affected {
                workspace,
                people: let_in,
            }),
        })
    }

    /// `id` as a channel of `workspace` that everyone there can see.
    async fn everyones_channel(&self, workspace: Uuid, id: &[u8]) -> Result<Uuid, Error> {
        let id = Uuid::from_slice(id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let (channel, public) = tokio::join!(
            self.conversation.channel(id),
            self.access.store().public_channels(workspace),
        );
        let theirs = channel
            .map_err(unavailable)?
            .is_some_and(|c| c.workspace_id == workspace);
        if !theirs || !public.map_err(unavailable)?.contains(&id) {
            return Err(Error::Invalid(contract::BAD_RULES_CHANNEL.into()));
        }
        Ok(id)
    }

    /// `principal` agrees to the asked workspace's rules: they can post
    /// once access has it. Agreed already, or never asked: unchanged.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NOT_A_MEMBER`);
    /// `Unavailable` when a module fails.
    pub async fn agree_to_rules(
        &self,
        principal: Uuid,
        asked: &contract::AgreeToRules,
    ) -> Result<Sanctioned<RulesScreening>, Error> {
        let w = self.screened_member(principal, &asked.workspace_id).await?;
        let row = self.screening_of(&w).await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some((_, change)) = Store::agree_in(&mut tx, w.id, principal)
            .await
            .map_err(unavailable)?
        else {
            return Ok(Sanctioned {
                value: self.screening_view(principal, w.id, row).await?,
                changed: false,
                affected: None,
            });
        };
        self.commit_logged(tx, w.id, &[change], None).await?;
        tracing::info!(workspace = %w.id, member = %principal, "agreed to the rules");
        Ok(Sanctioned {
            value: self.screening_view(principal, w.id, row).await?,
            changed: true,
            affected: Some(Affected::one(w.id, principal)),
        })
    }

    /// Asks `principal`, joining `w`, to agree to its rules when it
    /// screens (never its owner), in the join's transaction: the change for
    /// the join's outbox.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub(super) async fn ask_newcomer_in(
        tx: &mut PgConnection,
        w: &Workspace,
        principal: Uuid,
    ) -> Result<Option<Change>, Error> {
        if w.owner_id == principal {
            return Ok(None);
        }
        let row = Store::screening_in(tx, w.id)
            .await
            .map_err(unavailable)?
            .unwrap_or_else(|| default_for(w.kind));
        if !row.enabled {
            return Ok(None);
        }
        Ok(Some(
            Store::ask_to_agree_in(tx, w.id, principal)
                .await
                .map_err(unavailable)?,
        ))
    }
}

#[cfg(test)]
#[path = "screening_tests.rs"]
mod tests;
