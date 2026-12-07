//! A channel's settings (slice 5.3: `conversation.update_channel`,
//! `conversation.archive_channel`). The app joins conversation (the
//! channel), directory (who is in the workspace, its default channels)
//! and access (who may, who can see what).
//!
//! - Renaming and the topic need manage on the channel (its managers;
//!   admins manage every channel); moving needs `manage_channels` on the
//!   workspace (Admins), since a move shifts channels that aren't the
//!   caller's. A channel the caller can't see is "no such channel".
//! - A move is applied under the workspace's channel locks
//!   ([`Conversation::move_in`]) and says where every channel it shifted
//!   now is. Each member hears only the channels they can see: a private
//!   channel's place (or name) never reaches someone outside it.
//! - Slow mode (10.4) needs manage or `manage_messages` on the channel
//!   (moderators); one of the offered choices. Its cached place is
//!   forgotten so the next send asks again.
//! - Archiving needs manage and refuses the default channel. The channel
//!   leaves every list and nobody can post in it (its place is forgotten);
//!   it leaves the team's default channels in the same transaction. Its
//!   messages, files and access stay. Once per idempotency key.

use std::collections::{BTreeMap, HashSet};

use kizuna_contract_audit as audit;
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_conversation::settings::{
    self as contract, ChannelArchived, ChannelUpdated, PlacedChannel,
};
use kizuna_contract_conversation::{self as conv, TOPIC_MAX};
use kizuna_module_conversation::{self as conversation, Conversation, Placed};
use kizuna_module_directory::Directory;
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::once::{self, Key};
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A change to a channel, as each member should hear it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelChange {
    /// The caller's answer.
    pub value: ChannelUpdated,
    /// Each event and who hears it (the caller too: their other sessions).
    /// Nobody when nothing changed.
    pub told: Vec<(ChannelUpdated, Vec<Uuid>)>,
}

/// An archived channel, and who should hear of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Archived {
    pub value: ChannelArchived,
    /// Those who could see it. Nobody when replayed.
    pub audience: Vec<Uuid>,
    pub replayed: bool,
}

fn to_contract_place(p: &Placed) -> PlacedChannel {
    PlacedChannel {
        channel_id: p.channel.as_bytes().to_vec(),
        category_id: p
            .category
            .map(|c| c.as_bytes().to_vec())
            .unwrap_or_default(),
        position: p.position,
    }
}

impl Workspaces {
    /// Renames, sets the topic of or moves a channel `principal` can see.
    ///
    /// # Errors
    /// `NotFound` for a channel they can't see or a category of another
    /// workspace; `Forbidden` without manage (or, to move it,
    /// manage_channels); `Invalid` for a bad or taken name, a long topic
    /// or a malformed id; `Unavailable` when a module fails.
    pub async fn update_channel(
        &self,
        principal: Uuid,
        asked: &contract::UpdateChannel,
    ) -> Result<ChannelChange, Error> {
        let (c, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        if (asked.name.is_some() || asked.topic.is_some()) && !d.allows(ChannelPermission::Manage) {
            return Err(Error::Forbidden(contract::NO_MANAGE));
        }
        if asked.place.is_some() && !self.may(principal, w.id, Capability::ManageChannels).await {
            return Err(Error::Forbidden(contract::NO_ARRANGE));
        }
        let slowmode = match asked.slowmode_seconds {
            None => None,
            Some(_)
                if !d.allows(ChannelPermission::Manage)
                    && !d.allows(ChannelPermission::ManageMessages) =>
            {
                return Err(Error::Forbidden(contract::NO_SLOWMODE));
            }
            Some(s) if contract::SLOWMODE_CHOICES.contains(&s) => {
                Some(i32::try_from(s).unwrap_or(0))
            }
            Some(_) => return Err(Error::Invalid(contract::BAD_SLOWMODE.into())),
        };
        let name = asked
            .name
            .as_deref()
            .map(conv::channel_name)
            .transpose()
            .map_err(|why| Error::Invalid(why.into()))?;
        let topic = asked.topic.as_deref().map(str::trim);
        if topic.is_some_and(|t| t.chars().count() > TOPIC_MAX) {
            return Err(Error::Invalid(conv::TOPIC_TOO_LONG.into()));
        }
        let place = match &asked.place {
            None => None,
            Some(p) if p.category_id.is_empty() => Some((None, p.position)),
            Some(p) => Some((
                Some(
                    Uuid::from_slice(&p.category_id)
                        .map_err(|_| Error::Invalid(MALFORMED.into()))?,
                ),
                p.position,
            )),
        };

        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let renamed = Conversation::update_in(&mut tx, c.id, name.as_deref(), topic)
            .await
            .map_err(|e| match e {
                conversation::Error::NameTaken => {
                    Error::Invalid(conv::channel_taken(name.as_deref().unwrap_or_default()))
                }
                other => Error::Unavailable(other.to_string()),
            })?;
        let placed = match place {
            Some((category, position)) => {
                Conversation::move_in(&mut tx, w.id, c.id, category, position)
                    .await
                    .map_err(|e| match e {
                        conversation::Error::NoSuchCategory => {
                            Error::NotFound(conv::NO_SUCH_CATEGORY.into())
                        }
                        other => Error::Unavailable(other.to_string()),
                    })?
            }
            None => Vec::new(),
        };
        let slowed = match slowmode {
            Some(seconds) => Conversation::set_slowmode_in(&mut tx, c.id, seconds)
                .await
                .map_err(unavailable)?,
            None => false,
        };
        // In the workspace's log (10.5), in this transaction.
        let label = name.clone().unwrap_or_else(|| c.name.clone());
        if renamed {
            Logged::new(w.id, principal, audit::CHANNEL_UPDATED)
                .on(audit_log::CHANNEL, c.id, label.clone())
                .changed("name", c.name.clone(), label.clone())
                .changed(
                    "topic",
                    c.topic.clone(),
                    topic.map_or_else(|| c.topic.clone(), str::to_owned),
                )
                .write(&mut tx)
                .await?;
        }
        if slowed {
            Logged::new(w.id, principal, audit::SLOW_MODE_CHANGED)
                .on(audit_log::CHANNEL, c.id, label)
                .set(
                    "slowmode_seconds",
                    c.slowmode_seconds.to_string(),
                    slowmode.unwrap_or(c.slowmode_seconds).to_string(),
                )
                .write(&mut tx)
                .await?;
        }
        tx.commit().await.map_err(unavailable)?;
        if slowed {
            self.places.forget(c.id);
        }
        let renamed = renamed || slowed;
        if renamed || !placed.is_empty() {
            tracing::info!(channel = %c.id, by = %principal, renamed, moved = placed.len(), "channel updated");
        }
        let whole = ChannelUpdated {
            workspace_id: w.id.as_bytes().to_vec(),
            channel_id: c.id.as_bytes().to_vec(),
            name: name.unwrap_or(c.name),
            topic: topic.map_or(c.topic, str::to_owned),
            places: placed.iter().map(to_contract_place).collect(),
            slowmode_seconds: u32::try_from(slowmode.unwrap_or(c.slowmode_seconds)).unwrap_or(0),
        };
        if !renamed && placed.is_empty() {
            return Ok(ChannelChange {
                value: whole,
                told: Vec::new(),
            });
        }
        let told = self.tell_each(w.id, c.id, &whole, &placed).await?;
        let value = told
            .iter()
            .find(|(_, who)| who.contains(&principal))
            .map_or_else(|| whole.clone(), |(e, _)| e.clone());
        Ok(ChannelChange { value, told })
    }

    /// `whole` as each member of `ws` may hear it: the channel's name and
    /// topic if they can see it, the places of those they can see; nobody
    /// with nothing to hear. Public channels are everyone's; each private
    /// one is checked (decision cache; fail closed).
    async fn tell_each(
        &self,
        ws: Uuid,
        channel: Uuid,
        whole: &ChannelUpdated,
        placed: &[Placed],
    ) -> Result<Vec<(ChannelUpdated, Vec<Uuid>)>, Error> {
        let public = self
            .access
            .store()
            .public_channels(ws)
            .await
            .map_err(unavailable)?;
        let members = self.directory.members(ws).await.map_err(unavailable)?;
        let mut private: Vec<Uuid> = placed
            .iter()
            .map(|p| p.channel)
            .chain([channel])
            .filter(|id| !public.contains(id))
            .collect();
        private.sort_unstable();
        private.dedup();
        let mut seers = Vec::with_capacity(private.len());
        for &p in &private {
            let who: HashSet<Uuid> = self
                .who_see(members.clone(), ws, p, true)
                .await
                .into_iter()
                .collect();
            seers.push(who);
        }
        // Group the members by which private channels they see.
        let mut groups: BTreeMap<Vec<bool>, Vec<Uuid>> = BTreeMap::new();
        for m in members {
            let mask = seers.iter().map(|s| s.contains(&m)).collect();
            groups.entry(mask).or_default().push(m);
        }
        let sees = |mask: &[bool], id: Uuid| private.binary_search(&id).map_or(true, |i| mask[i]);
        Ok(groups
            .into_iter()
            .filter_map(|(mask, who)| {
                let theirs = ChannelUpdated {
                    workspace_id: whole.workspace_id.clone(),
                    places: placed
                        .iter()
                        .filter(|p| sees(&mask, p.channel))
                        .map(to_contract_place)
                        .collect(),
                    ..if sees(&mask, channel) {
                        whole.clone()
                    } else {
                        ChannelUpdated::default()
                    }
                };
                let anything = !theirs.channel_id.is_empty() || !theirs.places.is_empty();
                anything.then_some((theirs, who))
            })
            .collect())
    }

    /// [`Workspaces::archive_channel_once`] without a key.
    #[cfg(test)]
    pub async fn archive_channel(
        &self,
        principal: Uuid,
        asked: &contract::ArchiveChannel,
    ) -> Result<Archived, Error> {
        self.archive_channel_once(principal, asked, None).await
    }

    /// Archives a channel `principal` manages; once for `key`
    /// ([`super::once`]): a retry gets the same answer.
    ///
    /// # Errors
    /// `NotFound` for a channel they can't see (or archived already,
    /// without the key); `Forbidden` without manage; `Invalid` for the
    /// default channel or a malformed id; `Unavailable` when a module
    /// fails.
    pub async fn archive_channel_once(
        &self,
        principal: Uuid,
        asked: &contract::ArchiveChannel,
        key: Option<Key>,
    ) -> Result<Archived, Error> {
        const COMMAND: &str = contract::ARCHIVE_CHANNEL;
        let again = |value| Archived {
            value,
            audience: Vec::new(),
            replayed: true,
        };
        if let Some(done) = self.replay(principal, key, COMMAND).await? {
            return Ok(again(done));
        }
        let (c, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        if !d.allows(ChannelPermission::Manage) {
            return Err(Error::Forbidden(contract::NO_MANAGE));
        }
        if w.default_channel_id == Some(c.id) {
            return Err(Error::Invalid(contract::DEFAULT_CANT_ARCHIVE.into()));
        }
        // Who could see it, read while it is live.
        let public = self
            .access
            .store()
            .public_channels(w.id)
            .await
            .map_err(unavailable)?;
        let members = self.directory.members(w.id).await.map_err(unavailable)?;
        let audience = self
            .who_see(members, w.id, c.id, !public.contains(&c.id))
            .await;

        let value = ChannelArchived {
            workspace_id: w.id.as_bytes().to_vec(),
            channel_id: c.id.as_bytes().to_vec(),
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Some(done) = once::claimed(&mut tx, principal, key, COMMAND).await? {
            return Ok(again(done));
        }
        if !Conversation::archive_in(&mut tx, c.id, principal)
            .await
            .map_err(unavailable)?
        {
            // Archived by someone else just now.
            return Err(Error::NotFound(conv::joining::NO_SUCH_CHANNEL.into()));
        }
        Directory::drop_default_channel_in(&mut tx, w.id, c.id)
            .await
            .map_err(unavailable)?;
        Logged::new(w.id, principal, audit::CHANNEL_ARCHIVED)
            .on(audit_log::CHANNEL, c.id, c.name.clone())
            .write(&mut tx)
            .await?;
        once::recorded(&mut tx, principal, key, COMMAND, &value).await?;
        tx.commit().await.map_err(unavailable)?;
        self.places.forget(c.id);
        tracing::info!(channel = %c.id, workspace = %w.id, by = %principal, "channel archived");
        Ok(Archived {
            value,
            audience,
            replayed: false,
        })
    }
}

#[cfg(test)]
#[path = "channel_settings_tests.rs"]
mod tests;
