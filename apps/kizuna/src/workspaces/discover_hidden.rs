//! A server admin's Discover controls (slice 4.8 and its follow-up):
//! `directory.set_discover_hidden` hides a community from Discover or
//! shows it again (neither listed nor joinable while hidden; in the
//! workspace's audit log), and `directory.fetch_discover_hidden` lists
//! the hidden ones, the most recently hidden first, with when and by
//! whom. Only server admins, checked on every call.

use std::collections::HashSet;

use kizuna_contract_audit as audit;
use kizuna_contract_directory::discover as d;
use kizuna_module_directory::Directory;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::discover::discovered;
use super::invites::workspace_id;
use super::{Error, MALFORMED, Workspaces, unavailable};

impl Workspaces {
    /// `Forbidden` (`NOT_SERVER_ADMIN`) unless `principal` is one.
    async fn server_admin(&self, principal: Uuid) -> Result<(), Error> {
        if self
            .identity
            .is_server_admin(principal)
            .await
            .map_err(unavailable)?
        {
            Ok(())
        } else {
            Err(Error::Forbidden(d::NOT_SERVER_ADMIN))
        }
    }

    /// A page of the communities hidden from Discover, for a server admin.
    ///
    /// # Errors
    /// `Invalid` for half a cursor or a malformed id; `Forbidden`
    /// (`NOT_SERVER_ADMIN`); `Unavailable` when a module fails.
    pub async fn fetch_discover_hidden(
        &self,
        principal: Uuid,
        asked: &d::FetchDiscoverHidden,
    ) -> Result<d::HiddenWorkspaces, Error> {
        let before = match (asked.before_ms, asked.before_id.is_empty()) {
            (0, true) => None,
            (ms, false) if ms != 0 => Some((
                ms,
                Uuid::from_slice(&asked.before_id).map_err(|_| Error::Invalid(MALFORMED.into()))?,
            )),
            _ => return Err(Error::Invalid(d::HALF_A_CURSOR.into())),
        };
        self.server_admin(principal).await?;
        let limit = d::hidden_page_size(asked.limit) as usize;
        let (hidden, mine) = tokio::try_join!(
            async {
                self.directory
                    .discover_hidden(before, i64::try_from(limit + 1).unwrap_or(i64::MAX))
                    .await
                    .map_err(unavailable)
            },
            async {
                self.directory
                    .my_workspaces(principal)
                    .await
                    .map_err(unavailable)
            },
        )?;
        let mine: HashSet<Uuid> = mine.into_iter().map(|w| w.id).collect();
        let more = hidden.len() > limit;
        Ok(d::HiddenWorkspaces {
            workspaces: hidden
                .into_iter()
                .take(limit)
                .map(|h| {
                    let joined = mine.contains(&h.listed.id);
                    d::HiddenWorkspace {
                        workspace: Some(discovered(h.listed, joined)),
                        hidden_at_ms: h.hidden_at_ms,
                        hidden_by: h
                            .hidden_by
                            .map(|p| p.as_bytes().to_vec())
                            .unwrap_or_default(),
                    }
                })
                .collect(),
            more,
        })
    }

    /// A server admin hides the asked community from Discover, or shows
    /// it again: the setting now, and whether it changed.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` (`NOT_SERVER_ADMIN`);
    /// `NotFound` (`NOT_LISTED`) for no such community; `Unavailable` when
    /// a module fails.
    pub async fn set_discover_hidden(
        &self,
        principal: Uuid,
        asked: &d::SetDiscoverHidden,
    ) -> Result<(d::DiscoverHidden, bool), Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        self.server_admin(principal).await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some((changed, name)) =
            Directory::set_discover_hidden_in(&mut tx, workspace, asked.hidden, principal)
                .await
                .map_err(unavailable)?
        else {
            return Err(Error::NotFound(d::NOT_LISTED.into()));
        };
        if changed {
            Logged::new(workspace, principal, audit::DISCOVER_HIDDEN)
                .on(audit_log::WORKSPACE, workspace, name)
                .set(
                    "hidden",
                    audit_log::flag(!asked.hidden),
                    audit_log::flag(asked.hidden),
                )
                .write(&mut tx)
                .await?;
        }
        tx.commit().await.map_err(unavailable)?;
        if changed {
            tracing::info!(%workspace, by = %principal, hidden = asked.hidden, "Discover listing changed");
        }
        Ok((
            d::DiscoverHidden {
                workspace_id: asked.workspace_id.clone(),
                hidden: asked.hidden,
            },
            changed,
        ))
    }
}

#[cfg(test)]
#[path = "discover_hidden_tests.rs"]
mod tests;
