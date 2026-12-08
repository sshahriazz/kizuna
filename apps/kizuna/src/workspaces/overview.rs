//! Workspace settings → Overview (slice 4.6; `directory.update_workspace`,
//! `directory.transfer_ownership`, `messaging.fetch_workspace_stats`).
//!
//! - **Updating** needs `manage_workspace`: name (the slug stays),
//!   description, icon colour, the default channel (one every member can
//!   see: the base role views it) and a team's default channels (5.2: up
//!   to 10 public channels newcomers are put in); a community's owner makes
//!   it public or private (4.8; a team stays private) and sets its category
//!   and primary language ([`super::listing`]). Only what changed is written; then
//!   every member hears `directory.workspace_updated` (the gateway's), so
//!   a rename shows on every rail live.
//! - **Transferring** is the owner's: to another member who may manage the
//!   workspace (an admin). One transaction moves `owner_id` and the
//!   workspace#owner relationship (through the authz outbox). The old
//!   owner keeps their roles; they may then leave (4.5).
//!
//! - **Numbers** (`messaging.fetch_workspace_stats`, manage_workspace):
//!   members (directory's count), channels (conversation's) and messages
//!   posted this week (messaging's daily counts, kept in the background).
//!
//! Updating and transferring are in the workspace's audit log (10.5),
//! written in their transactions.

use kizuna_contract_audit as audit;
use kizuna_contract_authz::Capability;
use kizuna_contract_conversation::joining::{BAD_DEFAULT_CHANNELS, DEFAULT_CHANNELS_MAX};
use kizuna_contract_directory::{self as contract, discover};
use kizuna_contract_messaging::{self as messaging, stats};
use kizuna_module_access::{Change, Question};
use kizuna_module_directory::{Changes, Directory};
use kizuna_module_messaging::activity;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::invites::workspace_id;
use super::listing::{category_label, check_listing, listing_changes};
use super::{Error, MALFORMED, Workspaces, to_contract, unavailable};

/// The workspace after an update or a transfer, who to tell, and whether
/// anything changed (only then is anyone told).
#[derive(Debug, Clone, PartialEq)]
pub struct Updated {
    /// As the caller sees it.
    pub workspace: contract::Workspace,
    /// Every member now.
    pub audience: Vec<Uuid>,
    pub changed: bool,
}

/// What `asked` sets, checked as the contract says.
fn changes(asked: &contract::UpdateWorkspace) -> Result<Changes, Error> {
    let name = asked
        .name
        .as_deref()
        .map(contract::workspace_name)
        .transpose()
        .map_err(|why| Error::Invalid(why.into()))?;
    let description = asked
        .description
        .as_deref()
        .map(contract::workspace_description)
        .transpose()
        .map_err(|why| Error::Invalid(why.into()))?;
    let icon_colour = match (asked.icon_colour, asked.clear_icon_colour) {
        (Some(_), true) => return Err(Error::Invalid(contract::BAD_ICON_COLOUR.into())),
        (Some(c), false) if c >= contract::ICON_COLOURS => {
            return Err(Error::Invalid(contract::BAD_ICON_COLOUR.into()));
        }
        (Some(c), false) => i32::try_from(c).ok(),
        (None, _) => None,
    };
    let default_channel = if asked.default_channel_id.is_empty() {
        None
    } else {
        Some(
            Uuid::from_slice(&asked.default_channel_id)
                .map_err(|_| Error::Invalid(MALFORMED.into()))?,
        )
    };
    // A team's default channels (5.2): each once, in the order given.
    let default_channels = match &asked.default_channel_ids {
        None => None,
        Some(list) => {
            let mut ids: Vec<Uuid> = Vec::with_capacity(list.ids.len());
            for raw in &list.ids {
                let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            if ids.len() > DEFAULT_CHANNELS_MAX {
                return Err(Error::Invalid(BAD_DEFAULT_CHANNELS.into()));
            }
            Some(ids)
        }
    };
    // Its icon (11.5): a picture, or none.
    let icon = match (asked.icon_id.as_slice(), asked.clear_icon) {
        ([], false) => None,
        ([], true) => Some(None),
        (id, false) => Some(Some(
            Uuid::from_slice(id).map_err(|_| Error::Invalid(contract::BAD_ICON.into()))?,
        )),
        (_, true) => return Err(Error::Invalid(contract::BAD_ICON.into())),
    };
    // Public or private (4.8); unspecified leaves it.
    let visibility = match asked.visibility.map(contract::Visibility::try_from) {
        None | Some(Ok(contract::Visibility::Unspecified)) => None,
        Some(Ok(v)) => Some(v.as_db()),
        Some(Err(_)) => return Err(Error::Invalid(MALFORMED.into())),
    };
    let (category, language) = listing_changes(asked)?;
    Ok(Changes {
        name,
        description,
        icon_colour,
        clear_icon_colour: asked.clear_icon_colour,
        default_channel,
        default_channels,
        link_cards_off: asked.link_cards_off,
        icon,
        visibility,
        category,
        language,
    })
}

impl Workspaces {
    /// Whether `principal` may manage `workspace`.
    pub(super) async fn manages(&self, principal: Uuid, workspace: Uuid) -> bool {
        self.access
            .authorizer()
            .check(
                principal,
                Question::Workspace {
                    workspace,
                    capability: Capability::ManageWorkspace,
                },
            )
            .await
    }

    /// The workspace as `principal` sees it now, and its members.
    async fn updated(
        &self,
        principal: Uuid,
        workspace: Uuid,
        changed: bool,
    ) -> Result<Updated, Error> {
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
        let mut names = match view.default_channel_id {
            Some(id) => self.conversation.names(&[id]).await.map_err(unavailable)?,
            None => std::collections::HashMap::new(),
        };
        let channel = view.default_channel_id.and_then(|id| names.remove(&id));
        let audience = if changed {
            self.directory
                .members(workspace)
                .await
                .map_err(unavailable)?
        } else {
            Vec::new()
        };
        Ok(Updated {
            workspace: to_contract(view, channel),
            audience,
            changed,
        })
    }

    /// `principal` changes the asked workspace's settings.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, a bad name, description or colour, or
    /// a default channel not every member can see; `Forbidden` for someone
    /// not a member (`NOT_A_MEMBER`) or without manage_workspace
    /// (`NO_MANAGE`); `Unavailable` when a module fails.
    pub async fn update_workspace(
        &self,
        principal: Uuid,
        asked: &contract::UpdateWorkspace,
    ) -> Result<Updated, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let changes = changes(asked)?;
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
        if !self.manages(principal, workspace).await {
            return Err(Error::Forbidden(contract::NO_MANAGE));
        }
        // Who may get in (4.8): the owner's, and a team stays private.
        if let Some(v) = changes.visibility
            && v != view.visibility.as_db()
        {
            if view.kind != contract::Kind::Community {
                return Err(Error::Invalid(discover::TEAMS_ARE_PRIVATE.into()));
            }
            if view.owner_id != principal {
                return Err(Error::Forbidden(discover::VISIBILITY_OWNER_ONLY));
            }
        }
        // Its category and language (follow-up of 4.8): the owner's too.
        check_listing(
            &view,
            principal,
            (changes.category, changes.language.as_deref()),
        )?;
        if changes.default_channel.is_some() || changes.default_channels.is_some() {
            let public = self
                .access
                .store()
                .public_channels(workspace)
                .await
                .map_err(unavailable)?;
            if let Some(channel) = changes.default_channel
                && !public.contains(&channel)
            {
                return Err(Error::Invalid(contract::BAD_DEFAULT_CHANNEL.into()));
            }
            if let Some(channels) = &changes.default_channels
                && !channels.iter().all(|c| public.contains(c))
            {
                return Err(Error::Invalid(BAD_DEFAULT_CHANNELS.into()));
            }
        }
        let entry = self.settings_entry(principal, &view, &changes).await?;
        let joiners = self.default_joiners(&view, changes.default_channel).await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        Self::join_default_in(&mut tx, changes.default_channel, &joiners).await?;
        // Its icon (11.5): the row locked first, then the pictures swapped,
        // in the update's transaction.
        let before = match changes.icon {
            Some(_) => Directory::icon_in(&mut tx, workspace)
                .await
                .map_err(unavailable)?,
            None => None,
        };
        let changed = Directory::update_in(&mut tx, workspace, &changes)
            .await
            .map_err(unavailable)?;
        if let Some(next) = changes.icon
            && !Self::swap_picture_in(
                &mut tx,
                (
                    principal,
                    kizuna_module_media::Picture::Icon,
                    Some(workspace),
                ),
                before,
                next,
            )
            .await?
        {
            return Err(Error::Invalid(contract::BAD_ICON.into()));
        }
        if changed && entry.changes_anything() {
            entry.write(&mut tx).await?;
        }
        tx.commit().await.map_err(unavailable)?;
        if changed {
            tracing::info!(%workspace, by = %principal, "workspace settings changed");
        }
        self.updated(principal, workspace, changed).await
    }

    /// The asked workspace's numbers (Overview): members, channels and
    /// messages posted this week, read at once.
    ///
    /// # Errors
    /// `Invalid` for a malformed id; `Forbidden` for someone not a member
    /// (`NOT_A_MEMBER`) or without manage_workspace (`NO_STATS`);
    /// `Unavailable` when a module fails.
    pub async fn workspace_stats(
        &self,
        principal: Uuid,
        asked: &messaging::FetchWorkspaceStats,
    ) -> Result<messaging::WorkspaceStats, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
        if !self.manages(principal, workspace).await {
            return Err(Error::Forbidden(stats::NO_STATS));
        }
        let ((messages, as_of_ms), channels) = tokio::try_join!(
            async {
                activity::messages_in(&self.pool, workspace, stats::WEEK_DAYS)
                    .await
                    .map_err(unavailable)
            },
            async {
                self.conversation
                    .channel_count(workspace)
                    .await
                    .map_err(unavailable)
            },
        )?;
        Ok(messaging::WorkspaceStats {
            workspace_id: workspace.as_bytes().to_vec(),
            messages_this_week: u64::try_from(messages).unwrap_or(0),
            channel_count: u32::try_from(channels).unwrap_or(u32::MAX),
            member_count: u32::try_from(view.member_count).unwrap_or(0),
            as_of_ms,
        })
    }

    /// The owner, `principal`, hands the asked workspace to another member
    /// who may manage it.
    ///
    /// # Errors
    /// `Invalid` for a malformed id, oneself (`TRANSFER_TO_YOURSELF`) or
    /// someone who isn't a member who may manage it (`TRANSFER_TO_ADMIN`);
    /// `Forbidden` for someone not a member (`NOT_A_MEMBER`) or not the
    /// owner (`OWNER_ONLY`); `Unavailable` when a module fails.
    pub async fn transfer_ownership(
        &self,
        principal: Uuid,
        asked: &contract::TransferOwnership,
    ) -> Result<Updated, Error> {
        let workspace = workspace_id(&asked.workspace_id)?;
        let to =
            Uuid::from_slice(&asked.principal_id).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let view = self
            .directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(contract::NOT_A_MEMBER))?;
        if view.owner_id != principal {
            return Err(Error::Forbidden(contract::OWNER_ONLY));
        }
        if to == principal {
            return Err(Error::Invalid(contract::TRANSFER_TO_YOURSELF.into()));
        }
        let member = self
            .directory
            .membership(workspace, to)
            .await
            .map_err(unavailable)?
            .is_some();
        if !member || !self.manages(to, workspace).await {
            return Err(Error::Invalid(contract::TRANSFER_TO_ADMIN.into()));
        }
        let (from_label, to_label) =
            tokio::join!(self.person_label(principal), self.person_label(to));
        let entry = Logged::new(workspace, principal, audit::OWNERSHIP_TRANSFERRED)
            .on(audit_log::PERSON, to, to_label.clone())
            .set("owner", from_label, to_label);
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let Some((old, new)) = Directory::transfer_in(&mut tx, workspace, principal, to)
            .await
            .map_err(unavailable)?
        else {
            // Moved meanwhile: no longer theirs to give.
            return Err(Error::Forbidden(contract::OWNER_ONLY));
        };
        self.commit_logged(
            tx,
            workspace,
            &[Change::delete(old), Change::touch(new)],
            Some(&entry),
        )
        .await?;
        tracing::info!(%workspace, from = %principal, %to, "ownership transferred");
        self.updated(principal, workspace, true).await
    }
}

impl Workspaces {
    /// The log entry for `changes` to `view`'s settings (only what
    /// differs; channels by name).
    async fn settings_entry(
        &self,
        principal: Uuid,
        view: &kizuna_module_directory::Workspace,
        changes: &Changes,
    ) -> Result<Logged, Error> {
        let channels = if changes.default_channel.is_some() || changes.default_channels.is_some() {
            self.conversation
                .channels(view.id)
                .await
                .map_err(unavailable)?
        } else {
            Vec::new()
        };
        let names = |ids: &[Uuid]| -> String {
            let mut n: Vec<&str> = ids
                .iter()
                .filter_map(|id| {
                    channels
                        .iter()
                        .find(|c| c.id == *id)
                        .map(|c| c.name.as_str())
                })
                .collect();
            n.sort_unstable();
            n.join(", ")
        };
        let colour_now = if changes.clear_icon_colour {
            None
        } else {
            changes.icon_colour.or(view.icon_colour)
        };
        let name_now = changes.name.clone().unwrap_or_else(|| view.name.clone());
        let mut entry = Logged::new(view.id, principal, audit::WORKSPACE_UPDATED)
            .on(audit_log::WORKSPACE, view.id, name_now.clone())
            .changed("name", view.name.clone(), name_now)
            .changed(
                "description",
                view.description.clone(),
                changes
                    .description
                    .clone()
                    .unwrap_or_else(|| view.description.clone()),
            )
            .changed(
                "icon_colour",
                audit_log::colour(view.icon_colour),
                audit_log::colour(colour_now),
            )
            .changed(
                "visibility",
                view.visibility.as_db(),
                changes.visibility.unwrap_or(view.visibility.as_db()),
            )
            .changed(
                "category",
                view.category.label(),
                changes
                    .category
                    .map_or(view.category.label(), |c| category_label(Some(c))),
            )
            .changed(
                "language",
                view.language.clone(),
                changes
                    .language
                    .clone()
                    .unwrap_or_else(|| view.language.clone()),
            );
        if let Some(now) = changes.default_channel {
            let was: Vec<Uuid> = view.default_channel_id.into_iter().collect();
            entry = entry.changed("default_channel", names(&was), names(&[now]));
        }
        if let Some(now) = &changes.default_channels {
            entry = entry.changed(
                "default_channels",
                names(&view.default_channel_ids),
                names(now),
            );
        }
        Ok(entry)
    }
}

#[cfg(test)]
#[path = "overview_tests.rs"]
mod overview_tests;
