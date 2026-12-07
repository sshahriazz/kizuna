//! Messages in the running server (slice 6.1; docs/02 §9.1, docs/03
//! §5.5): the app joins conversation (where a channel is), access (who may
//! see or post), crypto (the data keys) and messaging (heads and messages),
//! since modules never call each other.
//!
//! - **Subscribing** ([`Workspaces::subscribable`]) keeps the channels the
//!   person can **see** (decision cache; fail closed) and lists the rest as
//!   refused, unknown ones included, so a channel can't be probed.
//! - **Sending** is [`super::send`]'s; delivering, after the commit, goes
//!   to [`Workspaces::listeners`].
//! - **Joining by invite** (4.2) writes "joined" in #general in the
//!   joiner's transaction, a system message sealed with the workspace's
//!   key, got ready before it ([`Workspaces::joined_key`]).
//! - **No key, no message.** With no Transit key configured, or OpenBao
//!   down and the key not cached, a send is refused as unavailable; the
//!   body is never stored in the clear.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::future::join_all;
use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_messaging as contract;
use kizuna_module_access::Resource;
use kizuna_module_conversation::{Located, Place};
use kizuna_module_crypto::{Owner, Prepared};
use moka::sync::Cache;
use sqlx::PgConnection;
use uuid::Uuid;

use super::send::{Content, Written, write};
use super::{Error, Workspaces, unavailable};

/// The server has no Transit key (or no AppRole to use it).
pub const NOT_SET_UP: &str = "This server can't send messages yet.";
/// OpenBao is down and the key isn't cached.
pub const CANT_SEND_NOW: &str = "Messages can't be sent right now. Try again shortly.";
/// Reading history with OpenBao down and a key not cached (or no Transit
/// key configured).
pub const CANT_READ_NOW: &str = "Messages can't be loaded right now. Try again shortly.";

/// Where each channel is (its workspace, or a DM and its people) and, for
/// a thread (9.3), its parent, cached: they don't change. Bounded, and
/// kept 10 minutes. Who may post is checked on every send regardless.
///
/// Archiving a channel (5.3) and changing a group DM's people (9.2)
/// evict it here ([`Places::forget`], after the commit); a DM's thread
/// takes its people from the DM's entry ([`Workspaces::places`]).
/// TODO(cluster): other nodes keep it up to 10 minutes.
#[derive(Clone)]
pub(super) struct Places(Cache<Uuid, Located>);

impl Places {
    /// Forgets where `channel` is (it was archived).
    pub(super) fn forget(&self, channel: Uuid) {
        self.0.invalidate(&channel);
    }
}

impl Default for Places {
    fn default() -> Self {
        Self(
            Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_secs(600))
                .build(),
        )
    }
}

/// Unix milliseconds of a UUIDv7 (what `messages.created_at` reads).
pub(super) fn created_ms(id: Uuid) -> i64 {
    id.get_timestamp().map_or(0, |t| {
        let (secs, nanos) = t.to_unix();
        i64::try_from(secs)
            .unwrap_or(i64::MAX / 1_000)
            .saturating_mul(1_000)
            .saturating_add(i64::from(nanos / 1_000_000))
    })
}

pub(super) fn bytes(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

impl Workspaces {
    /// Where each of `channels` that exists (and isn't archived) is. A
    /// DM's thread (9.3) is where its DM is now: its people are the DM's
    /// entry, which a change of people evicts.
    pub(super) async fn places(&self, channels: &[Uuid]) -> Result<HashMap<Uuid, Place>, Error> {
        let mut out = self.located(channels).await?;
        let homes: Vec<(Uuid, Uuid)> = out
            .iter()
            .filter(|(_, l)| matches!(l.place, Place::Dm(_)))
            .filter_map(|(c, l)| l.parent.map(|p| (*c, p)))
            .collect();
        if !homes.is_empty() {
            let parents: Vec<Uuid> = homes.iter().map(|(_, p)| *p).collect();
            let now = self.located(&parents).await?;
            for (thread, parent) in homes {
                match now.get(&parent) {
                    Some(home) => {
                        if let Some(l) = out.get_mut(&thread) {
                            l.place = home.place.clone();
                        }
                    }
                    None => {
                        out.remove(&thread);
                    }
                }
            }
        }
        Ok(out.into_iter().map(|(c, l)| (c, l.place)).collect())
    }

    /// Each of `channels`' place and parent: cached, else conversation's.
    async fn located(&self, channels: &[Uuid]) -> Result<HashMap<Uuid, Located>, Error> {
        let mut out = HashMap::with_capacity(channels.len());
        let mut ask = Vec::new();
        for &c in channels {
            match self.places.0.get(&c) {
                Some(located) => {
                    out.insert(c, located);
                }
                None => ask.push(c),
            }
        }
        if !ask.is_empty() {
            for (c, located) in self.conversation.places(&ask).await.map_err(unavailable)? {
                self.places.0.insert(c, located.clone());
                out.insert(c, located);
            }
        }
        Ok(out)
    }

    /// Whether `channel` is a forum (9.5), from the cache
    /// [`Workspaces::places`] fills (not in it: no).
    pub(super) fn is_forum(&self, channel: Uuid) -> bool {
        self.places.0.get(&channel).is_some_and(|l| l.forum)
    }

    /// The channel permission questions about `channel` name: a thread's
    /// parent (a thread has its parent's permissions, 9.3; asked of it,
    /// a revocation there counts at once and the decision is shared),
    /// else the channel itself. From the cache [`Workspaces::places`]
    /// fills; a thread not in it is asked about itself, which SpiceDB
    /// answers the same through its `parent` fact.
    pub(super) fn asked_of(&self, channel: Uuid) -> Uuid {
        self.places
            .0
            .get(&channel)
            .and_then(|l| l.parent)
            .unwrap_or(channel)
    }

    /// `channel`'s slow mode in seconds (10.4; 0 off), as the place cache
    /// has it (read by [`Workspaces::places`] just before).
    pub(super) fn slowmode_of(&self, channel: Uuid) -> i32 {
        self.places
            .0
            .get(&channel)
            .map_or(0, |l| l.slowmode_seconds)
    }

    /// Whether `principal` can see each of `channels` (in order): `see` from
    /// the decision cache, SpiceDB on a miss (fail closed); a channel that
    /// isn't known is not seen. Subscribing and resync share this.
    ///
    /// # Errors
    /// `Unavailable` when the channels' workspaces can't be read.
    pub(super) async fn can_see(
        &self,
        principal: Uuid,
        channels: &[Uuid],
    ) -> Result<Vec<bool>, Error> {
        let places = self.places(channels).await?;
        let a = self.access.authorizer();
        Ok(join_all(channels.iter().map(|c| {
            let known = places.get(c).map(Place::workspace);
            let asked = self.asked_of(*c);
            async move {
                match known {
                    Some(workspace) => a
                        .decide(
                            principal,
                            Resource::Channel {
                                workspace,
                                channel: asked,
                            },
                        )
                        .await
                        .allows(ChannelPermission::View),
                    None => false,
                }
            }
        }))
        .await)
    }

    /// Which of `asked` `principal` may hear live (those they can see), in
    /// the order asked, duplicates once; the rest are refused (unknown,
    /// malformed, or not theirs to see: one answer for all).
    ///
    /// # Errors
    /// `Invalid` past `SUBSCRIBE_MAX`; `Unavailable` when a module fails.
    pub async fn subscribable(
        &self,
        principal: Uuid,
        asked: &[Vec<u8>],
    ) -> Result<(Vec<Uuid>, contract::Subscribed), Error> {
        if asked.len() > contract::SUBSCRIBE_MAX {
            return Err(Error::Invalid(contract::TOO_MANY_CHANNELS.into()));
        }
        let mut ids = Vec::with_capacity(asked.len());
        let mut refused = Vec::new();
        for raw in asked {
            match Uuid::from_slice(raw) {
                Ok(id) if !ids.contains(&id) => ids.push(id),
                Ok(_) => {}
                Err(_) => refused.push(raw.clone()),
            }
        }
        let seen = self.can_see(principal, &ids).await?;
        let mut allowed = Vec::with_capacity(ids.len());
        for (c, ok) in ids.into_iter().zip(seen) {
            if ok {
                allowed.push(c);
            } else {
                refused.push(bytes(c));
            }
        }
        let reply = contract::Subscribed {
            channel_ids: allowed.iter().map(|c| bytes(*c)).collect(),
            refused,
        };
        Ok((allowed, reply))
    }

    /// Before a join's transaction: the key "joined" would be sealed with
    /// in `workspace` (its own), if it can be had now. `None` (logged): no
    /// Transit key configured, or OpenBao down and the key not cached; the
    /// join goes ahead without the message.
    pub(super) async fn joined_key(&self, workspace: Uuid) -> Option<Prepared> {
        let Some(keys) = &self.keys else {
            tracing::warn!(%workspace, "no data keys: joining without a message");
            return None;
        };
        match keys.prepare(Owner::Workspace(workspace)).await {
            Ok(key) => Some(key),
            Err(e) => {
                tracing::warn!(%workspace, error = %e, "no data key: joining without a message");
                None
            }
        }
    }

    /// In the joiner's transaction (`conn`): "joined" in `channel` (the
    /// workspace's #general), a system message by `joiner` sealed with
    /// `key` ([`Workspaces::joined_key`]).
    ///
    /// # Errors
    /// `Unavailable` when the database fails (the join fails with it).
    pub(super) async fn write_joined(
        &self,
        conn: &mut PgConnection,
        key: Prepared,
        (workspace, channel): (Uuid, Uuid),
        joiner: Uuid,
    ) -> Result<Option<Written>, Error> {
        let Some(keys) = &self.keys else {
            return Ok(None);
        };
        let joined = contract::SystemEvent {
            event: Some(contract::system_event::Event::Joined(contract::Joined {})),
        };
        match write(
            keys,
            conn,
            key,
            (Some(workspace), channel, Uuid::now_v7()),
            joiner,
            Content::System(joined),
        )
        .await
        {
            Ok(written) => {
                // The joiner has read their own "joined" (8.3): it never
                // shows as unread to them.
                let (seq, id) = written.at();
                kizuna_module_readstate::ReadStates::mark_in(
                    conn,
                    joiner,
                    &[kizuna_module_readstate::Mark {
                        channel,
                        workspace: Some(workspace),
                        seq,
                        message_id: Some(id),
                    }],
                )
                .await
                .map_err(unavailable)?;
                Ok(Some(written))
            }
            // Only when racing another node for the workspace's first key.
            Err(Error::Down(_, why)) => {
                tracing::warn!(%workspace, error = %why, "OpenBao down: joined without a message");
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Who of `online` (the people signed in on this node) may hear
    /// `channel`'s messages now: its workspace's members among them whose
    /// check says they can see it (decision cache; fail closed). Checked
    /// for every message, public channel or not, so a ban or a lost role
    /// stops delivery at once. One query and at most one check per person
    /// connected here, however large the workspace.
    ///
    /// A DM (no workspace): its participants among `online`.
    pub async fn listeners(
        &self,
        workspace: Option<Uuid>,
        channel: Uuid,
        online: &[Uuid],
    ) -> Vec<Uuid> {
        let Some(workspace) = workspace else {
            return match self.places(&[channel]).await {
                Ok(places) => match places.get(&channel) {
                    Some(Place::Dm(people)) => people
                        .iter()
                        .filter(|p| online.contains(p))
                        .copied()
                        .collect(),
                    _ => Vec::new(),
                },
                Err(e) => {
                    tracing::warn!(error = %e, %channel, "DM not readable: nobody told");
                    Vec::new()
                }
            };
        };
        let members = match self.directory.members_among(workspace, online).await {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(error = %e, %workspace, "members not readable: nobody told");
                return Vec::new();
            }
        };
        // Who may read a thread is who may read its parent (9.3): where it
        // is comes from the place cache, filled if need be (a forum post
        // just made, 9.5, isn't in it yet).
        if let Err(e) = self.places(&[channel]).await {
            tracing::warn!(error = %e, %channel, "channel not placed: asked about itself");
        }
        let asked = self.asked_of(channel);
        self.who_see(members, workspace, asked, true).await
    }
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;
