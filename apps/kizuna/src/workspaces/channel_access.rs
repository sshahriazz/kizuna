//! A channel's access (slices 5.2 and 10.2: `access.set_channel_access`,
//! `access.remove_channel_access`, `access.fetch_channel_access`): who can
//! see it, post in it and manage it, roles or people, for good or until a
//! time, evaluated by SpiceDB. 5.2 built the minimal list (people in a
//! private channel); 10.2 opens it to roles, ends and public channels (the
//! base role seeing a channel is what makes it public). Mutes are
//! [`super::channel_mutes`].
//!
//! - Needs `manage` on the channel (its managers; admins manage every
//!   channel). A channel the caller can't see is "no such channel".
//! - A person must be an active member of the workspace; a role must be
//!   the workspace's. Nobody but the owner changes the entry of the owner,
//!   or of someone or a role more senior than they are (10.4 follow-up).
//! - The change, its relationships and the outbox commit together; taking
//!   away is immediate in every check, adding counts once the relay has it.
//!   Someone new to a private channel by name is told with
//!   `conversation.channel_created` (the channel as they will see it), so
//!   their sidebar needn't wait for SpiceDB; someone already in it hears
//!   their new level; someone taken out hears so.
//! - Each change is in the workspace's audit log (10.5), written in its
//!   transaction.

use kizuna_contract_access::{self as contract, AccessLevel, channel_access as editor, roles};
use kizuna_contract_audit as audit;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::{self as conv, ChannelList};
use kizuna_module_access::{Level, Store, Who};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::{Affected, Error, MALFORMED, Workspaces, channel_list, unavailable};

/// What a change to a channel's access did, and who to tell.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessChange {
    /// The reply, and the event to the person whose access changed.
    pub change: contract::ChannelAccessChanged,
    /// The person on it; `None` for a role.
    pub person: Option<Uuid>,
    /// Whether anything changed (nobody is told otherwise).
    pub changed: bool,
    /// They weren't in a private channel by name before: the channel as
    /// they will see it (sent as `conversation.channel_created`).
    pub appeared: Option<conv::Channel>,
    /// Whose permissions it changed (10.3): the person, or for a role
    /// everyone in the workspace.
    pub affected: Option<Affected>,
}

fn level(asked: i32) -> Level {
    match AccessLevel::try_from(asked) {
        Ok(AccessLevel::See) => Level::See,
        Ok(AccessLevel::Manage) => Level::Manage,
        _ => Level::Post,
    }
}

pub(super) fn to_contract_level(level: Level) -> AccessLevel {
    match level {
        Level::See => AccessLevel::See,
        Level::Post => AccessLevel::Post,
        Level::Manage => AccessLevel::Manage,
    }
}

/// `who` as the wire names it: (role_id, principal_id).
fn ids(who: Who) -> (Vec<u8>, Vec<u8>) {
    match who {
        Who::Role(id) => (id.as_bytes().to_vec(), Vec::new()),
        Who::Person(id) => (Vec::new(), id.as_bytes().to_vec()),
    }
}

impl Workspaces {
    /// The channel `channel` names and its workspace, when `principal` may
    /// manage it.
    async fn managed(
        &self,
        principal: Uuid,
        channel: &[u8],
    ) -> Result<
        (
            kizuna_module_conversation::Channel,
            kizuna_module_directory::Workspace,
        ),
        Error,
    > {
        let (c, w, d) = self.visible_channel(principal, channel).await?;
        if !d.allows(ChannelPermission::Manage) {
            return Err(Error::Forbidden(contract::NO_MANAGE_CHANNEL));
        }
        Ok((c, w))
    }

    /// The person or role a change names: a member of `workspace`, or one
    /// of its roles.
    pub(super) async fn on_list(
        &self,
        workspace: Uuid,
        person: &[u8],
        role: &[u8],
    ) -> Result<Who, Error> {
        match (person.is_empty(), role.is_empty()) {
            (false, true) => {
                let person =
                    Uuid::from_slice(person).map_err(|_| Error::Invalid(MALFORMED.into()))?;
                if self
                    .directory
                    .members_among(workspace, &[person])
                    .await
                    .map_err(unavailable)?
                    .is_empty()
                {
                    return Err(Error::Invalid(contract::NOT_THEIR_WORKSPACE.into()));
                }
                Ok(Who::Person(person))
            }
            (true, false) => {
                let role = Uuid::from_slice(role).map_err(|_| Error::Invalid(MALFORMED.into()))?;
                self.access
                    .store()
                    .role(role)
                    .await
                    .map_err(unavailable)?
                    .filter(|(ws, _)| *ws == workspace)
                    .ok_or_else(|| Error::NotFound(roles::NO_SUCH_ROLE.into()))?;
                Ok(Who::Role(role))
            }
            _ => Err(Error::Invalid(contract::PERSON_OR_ROLE.into())),
        }
    }

    /// Refuses a change to the entry of the owner, or of someone or a
    /// role more senior than `principal` (the owner may change any).
    async fn below(
        &self,
        principal: Uuid,
        w: &kizuna_module_directory::Workspace,
        who: Who,
    ) -> Result<(), Error> {
        if w.owner_id == principal {
            return Ok(());
        }
        let store = self.access.store();
        let mine = store
            .highest_position(w.id, principal)
            .await
            .map_err(unavailable)?;
        let above = match who {
            Who::Person(p) => {
                p == w.owner_id
                    || store.highest_position(w.id, p).await.map_err(unavailable)? > mine
            }
            Who::Role(r) => store
                .role(r)
                .await
                .map_err(unavailable)?
                .is_some_and(|(_, role)| !role.is_base && role.position > mine),
        };
        if above {
            return Err(Error::Forbidden(contract::ACCESS_ABOVE));
        }
        Ok(())
    }

    /// Whose permissions a change of `who`'s access changed, if it did.
    async fn affected_by(
        &self,
        workspace: Uuid,
        who: Who,
        changed: bool,
    ) -> Result<Option<Affected>, Error> {
        Ok(match (changed, who) {
            (false, _) => None,
            (true, Who::Person(p)) => Some(Affected::one(workspace, p)),
            (true, Who::Role(_)) => Some(self.everyone_in(workspace).await?),
        })
    }

    /// How many people `channel` of `workspace` has by its access list,
    /// and whether it is private.
    async fn people_in(&self, workspace: Uuid, channel: Uuid) -> Result<(u32, bool), Error> {
        let store = self.access.store();
        let (counts, public) = tokio::try_join!(
            store.people_counts(workspace),
            store.public_channels(workspace)
        )
        .map_err(unavailable)?;
        let count = counts
            .get(&channel)
            .and_then(|n| u32::try_from(*n).ok())
            .unwrap_or(0);
        Ok((count, !public.contains(&channel)))
    }

    /// Puts a member or a role on a channel at a level, for good or until a
    /// time, or changes theirs.
    ///
    /// # Errors
    /// `NotFound` for a channel the caller can't see or a role that isn't
    /// there; `Forbidden` without manage on it; `Invalid` for someone who
    /// isn't a member, neither or both of a person and a role, a bad end or
    /// a malformed id; `Unavailable` when a module fails.
    pub async fn set_channel_access(
        &self,
        principal: Uuid,
        asked: &contract::SetChannelAccess,
    ) -> Result<AccessChange, Error> {
        let until = roles::until(asked.until_ms, super::files::now_ms())
            .map_err(|why| Error::Invalid(why.into()))?;
        let (c, w) = self.managed(principal, &asked.channel_id).await?;
        let who = self
            .on_list(w.id, &asked.principal_id, &asked.role_id)
            .await?;
        self.below(principal, &w, who).await?;
        let (mut level, mut until) = (level(asked.level), until);
        let label = self.who_label(who).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        // Only adding (G66): someone on it keeps what they have.
        let keeps = if asked.only_add {
            Store::level_of_in(&mut tx, c.id, who)
                .await
                .map_err(unavailable)?
        } else {
            None
        };
        let (changes, before) = if let Some((theirs, end)) = keeps {
            (level, until) = (theirs, end);
            (Vec::new(), Some(theirs))
        } else {
            Store::set_level_for_in(&mut tx, w.id, c.id, who, level, until, principal)
                .await
                .map_err(unavailable)?
        };
        let entry = (!changes.is_empty()).then(|| {
            Logged::new(w.id, principal, audit::CHANNEL_ACCESS_SET)
                .on(audit_log::CHANNEL, c.id, c.name.clone())
                .set("who", label.clone(), label)
                .set(
                    "level",
                    audit_log::level_name(before),
                    audit_log::level_name(Some(level)),
                )
                .set("until", "", audit_log::ms(until))
        });
        self.commit_logged(tx, w.id, &changes, entry.as_ref())
            .await?;
        let (count, private) = self.people_in(w.id, c.id).await?;
        let changed = !changes.is_empty();
        if changed {
            tracing::info!(channel = %c.id, who = ?who, by = %principal, "channel access set");
        }
        let person = match who {
            Who::Person(p) => Some(p),
            Who::Role(_) => None,
        };
        if changed && let Some(p) = person {
            // Search finds the channel at once (12.2).
            self.access.viewable_changed(p, w.id);
        }
        let joins = channel_list(w.kind, w.channel_list.as_deref()) == ChannelList::Joined;
        let appeared = (person.is_some() && before.is_none() && private).then(|| {
            let mut channel = super::channels::to_contract_channel(
                c.clone(),
                count,
                true,
                (level >= Level::Post, level >= Level::Manage),
            );
            channel.joined = joins;
            channel
        });
        let (role_id, principal_id) = ids(who);
        Ok(AccessChange {
            change: contract::ChannelAccessChanged {
                workspace_id: w.id.as_bytes().to_vec(),
                channel_id: c.id.as_bytes().to_vec(),
                principal_id,
                level: to_contract_level(level).into(),
                member_count: count,
                role_id,
                until_ms: until.unwrap_or(0),
                is_private: private,
            },
            person,
            changed,
            appeared,
            affected: self.affected_by(w.id, who, changed).await?,
        })
    }

    /// Takes a person or a role off a channel (a person keeps access
    /// through a role). Not on it: nothing changes.
    ///
    /// # Errors
    /// As [`Workspaces::set_channel_access`].
    pub async fn remove_channel_access(
        &self,
        principal: Uuid,
        asked: &contract::RemoveChannelAccess,
    ) -> Result<AccessChange, Error> {
        let (c, w) = self.managed(principal, &asked.channel_id).await?;
        let who = self
            .on_list(w.id, &asked.principal_id, &asked.role_id)
            .await?;
        self.below(principal, &w, who).await?;
        let label = self.who_label(who).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let was = Store::level_of_in(&mut tx, c.id, who)
            .await
            .map_err(unavailable)?
            .map(|(l, _)| l);
        let changes = Store::remove_who_in(&mut tx, c.id, who)
            .await
            .map_err(unavailable)?;
        let entry = (!changes.is_empty()).then(|| {
            Logged::new(w.id, principal, audit::CHANNEL_ACCESS_REMOVED)
                .on(audit_log::CHANNEL, c.id, c.name.clone())
                .set("who", label.clone(), label)
                .set("level", audit_log::level_name(was), "")
        });
        self.commit_logged(tx, w.id, &changes, entry.as_ref())
            .await?;
        let changed = !changes.is_empty();
        if changed {
            tracing::info!(channel = %c.id, who = ?who, by = %principal, "channel access removed");
        }
        let (count, private) = self.people_in(w.id, c.id).await?;
        let (role_id, principal_id) = ids(who);
        Ok(AccessChange {
            change: contract::ChannelAccessChanged {
                workspace_id: w.id.as_bytes().to_vec(),
                channel_id: c.id.as_bytes().to_vec(),
                principal_id,
                level: AccessLevel::Unspecified.into(),
                member_count: count,
                role_id,
                until_ms: 0,
                is_private: private,
            },
            person: match who {
                Who::Person(p) => Some(p),
                Who::Role(_) => None,
            },
            changed,
            appeared: None,
            affected: self.affected_by(w.id, who, changed).await?,
        })
    }

    /// A channel's list and its mutes in force, for its managers and for
    /// those who may mute there.
    ///
    /// # Errors
    /// `NotFound` for a channel the caller can't see; `Forbidden` without
    /// manage or mute there; `Unavailable` when a module fails.
    pub async fn fetch_channel_access(
        &self,
        principal: Uuid,
        asked: &editor::FetchChannelAccess,
    ) -> Result<editor::ChannelAccessList, Error> {
        let (c, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        if !d.allows(ChannelPermission::Manage) && !d.allows(ChannelPermission::Mute) {
            return Err(Error::Forbidden(editor::NO_SEE_ACCESS));
        }
        let store = self.access.store();
        let (entries, mutes, public) = tokio::try_join!(
            store.access_list(c.id),
            store.mutes_of(c.id),
            store.public_channels(w.id)
        )
        .map_err(unavailable)?;
        Ok(editor::ChannelAccessList {
            workspace_id: w.id.as_bytes().to_vec(),
            channel_id: c.id.as_bytes().to_vec(),
            is_private: !public.contains(&c.id),
            entries: entries
                .into_iter()
                .map(|e| {
                    let (role_id, principal_id) = ids(e.who);
                    editor::ChannelAccessEntry {
                        role_id,
                        principal_id,
                        level: to_contract_level(e.level).into(),
                        until_ms: e.until_ms.unwrap_or(0),
                    }
                })
                .collect(),
            mutes: mutes
                .into_iter()
                .map(|m| super::channel_mutes::to_contract_mute(w.id, c.id, m))
                .collect(),
        })
    }
}

#[cfg(test)]
#[path = "channel_access_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "channel_access_property_tests.rs"]
mod property_tests;
