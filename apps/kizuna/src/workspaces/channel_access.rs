//! A private channel's people (slice 5.2: `access.set_channel_access`,
//! `access.remove_channel_access`): the minimal access list, people only
//! (roles, public channels and ends are 10.2's editor). The app joins
//! conversation (the channel), directory (who is in the workspace) and
//! access (who may change it, the list, the authz outbox).
//!
//! - Needs `manage` on the channel (its managers; admins manage every
//!   channel). A channel the caller can't see is "no such channel".
//! - The person must be an active member of the workspace.
//! - The change, its relationships and the outbox commit together. Someone
//!   new to the channel is told with `conversation.channel_created` (the
//!   channel as they will see it), so their sidebar needn't wait for
//!   SpiceDB; someone already in it hears their new level; someone taken
//!   out hears so (taking away is immediate in every check).

use kizuna_contract_access::{self as contract, AccessLevel};
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::{self as conv, ChannelList};
use kizuna_module_access::{Level, Store, outbox};
use uuid::Uuid;

use super::{Error, MALFORMED, Workspaces, channel_list, unavailable};

/// What a change to a channel's people did, and who to tell.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessChange {
    /// The reply, and the event to the person whose access changed.
    pub change: contract::ChannelAccessChanged,
    /// The person.
    pub to: Uuid,
    /// Whether anything changed (nobody is told otherwise).
    pub changed: bool,
    /// They weren't in it by name before: the channel as they will see it
    /// (sent as `conversation.channel_created`).
    pub appeared: Option<conv::Channel>,
}

fn level(asked: i32) -> Level {
    match AccessLevel::try_from(asked) {
        Ok(AccessLevel::See) => Level::See,
        Ok(AccessLevel::Manage) => Level::Manage,
        _ => Level::Post,
    }
}

fn to_contract_level(level: Level) -> AccessLevel {
    match level {
        Level::See => AccessLevel::See,
        Level::Post => AccessLevel::Post,
        Level::Manage => AccessLevel::Manage,
    }
}

impl Workspaces {
    /// The private channel `channel` names, its workspace and the person
    /// `person` names, when `principal` may manage it and the person is a
    /// member there.
    async fn managed_private(
        &self,
        principal: Uuid,
        channel: &[u8],
        person: &[u8],
    ) -> Result<
        (
            kizuna_module_conversation::Channel,
            kizuna_module_directory::Workspace,
            Uuid,
        ),
        Error,
    > {
        let person = Uuid::from_slice(person).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let (c, w, d) = self.visible_channel(principal, channel).await?;
        if !d.allows(ChannelPermission::Manage) {
            return Err(Error::Forbidden(contract::NO_MANAGE_CHANNEL));
        }
        let public = self
            .access
            .store()
            .public_channels(w.id)
            .await
            .map_err(unavailable)?;
        if public.contains(&c.id) {
            return Err(Error::Invalid(contract::PUBLIC_CHANNEL.into()));
        }
        if self
            .directory
            .members_among(w.id, &[person])
            .await
            .map_err(unavailable)?
            .is_empty()
        {
            return Err(Error::Invalid(contract::NOT_THEIR_WORKSPACE.into()));
        }
        Ok((c, w, person))
    }

    /// How many people `channel` of `workspace` has by its access list.
    async fn people_in(&self, workspace: Uuid, channel: Uuid) -> Result<u32, Error> {
        Ok(self
            .access
            .store()
            .people_counts(workspace)
            .await
            .map_err(unavailable)?
            .get(&channel)
            .and_then(|n| u32::try_from(*n).ok())
            .unwrap_or(0))
    }

    /// Puts a member in a private channel at a level, or changes theirs.
    ///
    /// # Errors
    /// `NotFound` for a channel the caller can't see; `Forbidden` without
    /// manage on it; `Invalid` for a public channel, someone who isn't a
    /// member or a malformed id; `Unavailable` when a module fails.
    pub async fn set_channel_access(
        &self,
        principal: Uuid,
        asked: &contract::SetChannelAccess,
    ) -> Result<AccessChange, Error> {
        let (c, w, person) = self
            .managed_private(principal, &asked.channel_id, &asked.principal_id)
            .await?;
        let level = level(asked.level);
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let (changes, before) = Store::set_level_in(&mut tx, w.id, c.id, person, level, principal)
            .await
            .map_err(unavailable)?;
        let pending = outbox::record(&mut tx, w.id, &changes)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        let count = self.people_in(w.id, c.id).await?;
        let changed = !changes.is_empty();
        if changed {
            tracing::info!(channel = %c.id, member = %person, by = %principal, "channel access set");
        }
        let joins = channel_list(w.kind, w.channel_list.as_deref()) == ChannelList::Joined;
        let appeared = before.is_none().then(|| {
            let mut channel = super::channels::to_contract_channel(
                c.clone(),
                count,
                true,
                (level >= Level::Post, level >= Level::Manage),
            );
            channel.joined = joins;
            channel
        });
        Ok(AccessChange {
            change: contract::ChannelAccessChanged {
                workspace_id: w.id.as_bytes().to_vec(),
                channel_id: c.id.as_bytes().to_vec(),
                principal_id: person.as_bytes().to_vec(),
                level: to_contract_level(level).into(),
                member_count: count,
            },
            to: person,
            changed,
            appeared,
        })
    }

    /// Takes someone out of a private channel (access through a role
    /// stays). Not in it by name: nothing changes.
    ///
    /// # Errors
    /// As [`Workspaces::set_channel_access`].
    pub async fn remove_channel_access(
        &self,
        principal: Uuid,
        asked: &contract::RemoveChannelAccess,
    ) -> Result<AccessChange, Error> {
        let (c, w, person) = self
            .managed_private(principal, &asked.channel_id, &asked.principal_id)
            .await?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let changes = Store::remove_person_in(&mut tx, c.id, person)
            .await
            .map_err(unavailable)?;
        let pending = outbox::record(&mut tx, w.id, &changes)
            .await
            .map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        let changed = !changes.is_empty();
        if changed {
            tracing::info!(channel = %c.id, member = %person, by = %principal, "channel access removed");
        }
        Ok(AccessChange {
            change: contract::ChannelAccessChanged {
                workspace_id: w.id.as_bytes().to_vec(),
                channel_id: c.id.as_bytes().to_vec(),
                principal_id: person.as_bytes().to_vec(),
                level: AccessLevel::Unspecified.into(),
                member_count: self.people_in(w.id, c.id).await?,
            },
            to: person,
            changed,
            appeared: None,
        })
    }
}

#[cfg(test)]
#[path = "channel_access_tests.rs"]
mod tests;
