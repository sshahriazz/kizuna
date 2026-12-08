//! Discover and open join (slice 4.8; docs/design/workspace-kinds.md §6):
//! `directory.discover_workspaces`, `preview_workspace`, `join_workspace`
//! and `set_discover_hidden`; and what every join does once directory has
//! made the membership ([`Workspaces::welcome`], an invite's too).
//!
//! - **Listed:** a public community with a description, rules screening
//!   on (access; a community without a stored setting screens), old and
//!   big enough (`[directory] discover_min_age_hours`,
//!   `discover_min_members`), not hidden by a server admin. Anything else
//!   is `NOT_LISTED`, the same answer for a private community as for none.
//! - **Joining** checks the rules again in its transaction, then does what
//!   accepting an invite does: refused when banned, a team's default
//!   channels, the rules screening ask, the member relationship, "joined"
//!   in #general, and `member.joined` in the workspace's audit log (via
//!   discover or invite). Once per idempotency key. The gateway limits it
//!   per account and per address.
//! - **Hiding** is a server admin's: neither listed nor joinable while
//!   hidden; in the workspace's audit log.

use std::collections::HashSet;

use kizuna_contract_audit as audit;
use kizuna_contract_directory::{self as contract, discover as d};
use kizuna_module_access::{Change, Store, outbox};
use kizuna_module_conversation::Conversation;
use kizuna_module_crypto::Prepared;
use kizuna_module_directory::{AcceptError, Accepted, Directory, Listed, Listing};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::invites::{Joined, workspace_id};
use super::once::{self, Key};
use super::send::published;
use super::{Error, Workspaces, to_contract, unavailable};

/// How someone got in, for the audit log.
pub(super) const VIA_INVITE: &str = "invite";
pub(super) const VIA_DISCOVER: &str = "discover";

fn discovered(l: Listed, joined: bool) -> d::Discovered {
    d::Discovered {
        id: l.id.as_bytes().to_vec(),
        name: l.name,
        description: l.description,
        icon_colour: l.icon_colour.and_then(|c| u32::try_from(c).ok()),
        member_count: u32::try_from(l.member_count).unwrap_or(0),
        created_at_ms: l.created_at_ms,
        joined,
    }
}

impl Workspaces {
    /// The server's listing rules.
    fn discover_rules(&self) -> Listing {
        let d = self.config.discover;
        Listing {
            min_age_secs: i64::from(d.min_age_hours) * 3_600,
            min_members: i32::try_from(d.min_members).unwrap_or(i32::MAX),
        }
    }

    /// Whether `workspace` (a community) screens newcomers.
    async fn screens(&self, workspace: Uuid) -> Result<bool, Error> {
        Ok(self
            .access
            .store()
            .screening(workspace)
            .await
            .map_err(unavailable)?
            .is_none_or(|s| s.enabled))
    }

    /// `workspace` if it is listed, screening included; else `NOT_LISTED`.
    async fn listed(&self, workspace: Uuid) -> Result<Listed, Error> {
        let (listed, screens) = tokio::join!(
            self.directory.listed(self.discover_rules(), workspace),
            self.screens(workspace),
        );
        match listed.map_err(unavailable)? {
            Some(l) if screens? => Ok(l),
            _ => Err(Error::NotFound(d::NOT_LISTED.into())),
        }
    }

    /// The listed communities matching the asked search, most members
    /// first, with whether `principal` is in each.
    ///
    /// # Errors
    /// `Invalid` for a search that's too long; `Unavailable` when a module
    /// fails.
    pub async fn discover_workspaces(
        &self,
        principal: Uuid,
        asked: &d::DiscoverWorkspaces,
    ) -> Result<d::DiscoveredWorkspaces, Error> {
        if asked.query.trim().chars().count() > d::DISCOVER_QUERY_MAX {
            return Err(Error::Invalid(d::QUERY_TOO_LONG.into()));
        }
        let limit = i64::from(d::page_size(asked.limit));
        let except = self
            .access
            .store()
            .screening_off()
            .await
            .map_err(unavailable)?;
        let ((rows, total), mine) = tokio::try_join!(
            async {
                self.directory
                    .discover(
                        self.discover_rules(),
                        &asked.query,
                        &except,
                        (i64::from(asked.offset), limit),
                    )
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
        Ok(d::DiscoveredWorkspaces {
            workspaces: rows
                .into_iter()
                .map(|l| {
                    let joined = mine.contains(&l.id);
                    discovered(l, joined)
                })
                .collect(),
            total: u32::try_from(total).unwrap_or(u32::MAX),
        })
    }

    /// A listed community before joining: its card and the names of the
    /// channels everyone there sees.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `NotFound` (`NOT_LISTED`);
    /// `Unavailable` when a module fails.
    pub async fn preview_workspace(
        &self,
        principal: Uuid,
        asked: &d::PreviewWorkspace,
    ) -> Result<d::WorkspacePreview, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let listed = self.listed(workspace).await?;
        let (channels, public, member) = tokio::join!(
            self.conversation.channels(workspace),
            self.access.store().public_channels(workspace),
            self.directory.membership(workspace, principal),
        );
        let public = public.map_err(unavailable)?;
        let channel_names = channels
            .map_err(unavailable)?
            .into_iter()
            .filter(|c| public.contains(&c.id))
            .take(d::PREVIEW_CHANNELS_MAX)
            .map(|c| c.name)
            .collect();
        let joined = member.map_err(unavailable)?.is_some();
        Ok(d::WorkspacePreview {
            workspace: Some(discovered(listed, joined)),
            channel_names,
            rules_screening: true,
        })
    }

    /// [`Workspaces::join_workspace_once`] without a key.
    #[cfg(test)]
    pub async fn join_workspace(&self, principal: Uuid, workspace: Uuid) -> Result<Joined, Error> {
        let asked = d::JoinWorkspace {
            workspace_id: workspace.as_bytes().to_vec(),
        };
        self.join_workspace_once(principal, &asked, None).await
    }

    /// Joins `principal` to a listed community without an invite (once for
    /// `key`), as accepting an invite does.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or a key used for another command;
    /// `NotFound` (`NOT_LISTED`); `Forbidden` (`BANNED`); `Unavailable`
    /// when a module fails.
    pub async fn join_workspace_once(
        &self,
        principal: Uuid,
        asked: &d::JoinWorkspace,
        idem: Option<Key>,
    ) -> Result<Joined, Error> {
        const COMMAND: &str = d::JOIN_WORKSPACE;
        if let Some(workspace) = self.replay(principal, idem, COMMAND).await? {
            return Ok(Joined {
                workspace,
                joined: false,
                posted: None,
                replayed: true,
            });
        }
        let workspace = workspace_id(&asked.workspace_id)?;
        if !self.screens(workspace).await? {
            return Err(Error::NotFound(d::NOT_LISTED.into()));
        }
        // Got before the transaction, as for invites.
        let fresh = self
            .directory
            .members_among(workspace, &[principal])
            .await
            .map_err(unavailable)?
            .is_empty();
        let key = if fresh {
            self.joined_key(workspace).await.map(|k| (workspace, k))
        } else {
            None
        };
        let label = self.person_label(principal).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Some(workspace) = once::claimed(&mut tx, principal, idem, COMMAND).await? {
            return Ok(Joined {
                workspace,
                joined: false,
                posted: None,
                replayed: true,
            });
        }
        let accepted =
            match Directory::join_listed_in(&mut tx, self.discover_rules(), workspace, principal)
                .await
            {
                Ok(Some(a)) => a,
                Ok(None) => return Err(Error::NotFound(d::NOT_LISTED.into())),
                Err(AcceptError::Database(e)) => return Err(Error::Unavailable(e)),
                Err(_) => return Err(Error::NotFound(d::NOT_LISTED.into())),
            };
        self.welcome(
            tx,
            accepted,
            principal,
            key,
            (VIA_DISCOVER, label),
            (idem, COMMAND),
        )
        .await
    }

    /// What every join does once directory has made the membership
    /// (`accepted`, in `tx`): refused when banned there (rolled back), a
    /// team's default channels, rules screening's ask, the relationships,
    /// `member.joined` in the audit log, "joined" in #general (sealed with
    /// `key`); then the answer, kept for `idem`, and the commit. One who
    /// was in already changes nothing.
    ///
    /// # Errors
    /// `Forbidden` (`BANNED`); `Unavailable` when a module fails.
    pub(super) async fn welcome(
        &self,
        mut tx: Transaction<'_, Postgres>,
        mut accepted: Accepted,
        principal: Uuid,
        key: Option<(Uuid, Prepared)>,
        (via, label): (&'static str, String),
        (idem, command): (Option<Key>, &'static str),
    ) -> Result<Joined, Error> {
        let workspace = accepted.workspace.id;
        let mut written = None;
        let mut pending = None;
        if accepted.joined {
            if Store::banned(&mut tx, workspace, principal)
                .await
                .map_err(unavailable)?
            {
                // Rolled back: nothing joined, nothing counted.
                return Err(Error::Forbidden(contract::BANNED));
            }
            // A team's newcomers are also in its default channels (5.2).
            let public = self
                .access
                .store()
                .public_channels(workspace)
                .await
                .map_err(unavailable)?;
            Self::join_defaults_in(&mut tx, &accepted.workspace, &public, principal).await?;
            let mut changes: Vec<Change> = std::mem::take(&mut accepted.facts)
                .into_iter()
                .map(Change::touch)
                .collect();
            // Rules screening (10.6): asked to agree before posting.
            changes.extend(Self::ask_newcomer_in(&mut tx, &accepted.workspace, principal).await?);
            pending = Some(
                outbox::record(&mut tx, workspace, &changes)
                    .await
                    .map_err(unavailable)?,
            );
            Logged::new(workspace, principal, audit::MEMBER_JOINED)
                .on(audit_log::PERSON, principal, label)
                .set("via", "", via)
                .write(&mut tx)
                .await?;
            if let (Some(general), Some((ws, key))) = (accepted.workspace.default_channel_id, key)
                && ws == workspace
            {
                written = self
                    .write_joined(&mut tx, key, (workspace, general), principal)
                    .await?;
            }
        }
        let channel = match accepted.workspace.default_channel_id {
            Some(id) => Conversation::names_in(&mut tx, &[id])
                .await
                .map_err(unavailable)?
                .remove(&id),
            None => None,
        };
        let answer = to_contract(accepted.workspace, channel);
        // Committed when they joined, or to keep the key's answer; one who
        // was in already, sent without a key, changed nothing.
        if accepted.joined || idem.is_some() {
            once::recorded(&mut tx, principal, idem, command, &answer).await?;
            tx.commit().await.map_err(unavailable)?;
            if written.is_some() {
                self.relay.committed();
            }
        }
        if let Some(pending) = &pending {
            self.access.committed(pending);
            tracing::info!(%workspace, member = %principal, via, "joined");
        }
        Ok(Joined {
            workspace: answer,
            joined: accepted.joined,
            posted: written.map(published),
            replayed: false,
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
        if !self
            .identity
            .is_server_admin(principal)
            .await
            .map_err(unavailable)?
        {
            return Err(Error::Forbidden(d::NOT_SERVER_ADMIN));
        }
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
#[path = "discover_tests.rs"]
mod tests;
