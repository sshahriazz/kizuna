//! Browsing, joining, leaving and hiding channels (slice 5.2;
//! docs/design/workspace-kinds.md §2): what each person's sidebar lists.
//! The app joins conversation (channels, who joined or hid which),
//! directory (the workspace's kind, list and default channels) and access
//! (which channels are public, who can see what).
//!
//! - **A team** (JOINED list) lists the channels the person joined, the
//!   default channel (#general: everyone is in it and stays, with a
//!   `channel_members` row since 12.2) and the private channels they are
//!   in. Newcomers are also put in the workspace's default channels; a
//!   channel's creator is in it.
//! - **A community** (ALL list) lists every channel the person can see;
//!   hidden ones are flagged, and the app leaves them out.
//! - Joining posts "joined" in the channel, as joining a workspace does in
//!   #general. Joining is a sidebar subscription, not access: a channel
//!   the person can't see is "no such channel".
//! - Unread counts follow the sidebar: a channel not joined, or hidden,
//!   doesn't count.

use std::collections::{HashMap, HashSet};

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::joining::{
    self as contract, BROWSE_MAX, BROWSE_QUERY_MAX, DEFAULT_STAYS, EVERY_CHANNEL_LISTED,
    LEAVE_INSTEAD, NO_SUCH_CHANNEL,
};
use kizuna_contract_conversation::{self as conv, ChannelList};
use kizuna_module_access::{Decision, Resource, Store, outbox};
use kizuna_module_conversation::{self as conversation, Conversation};
use kizuna_module_directory::Workspace;
use sqlx::PgConnection;
use uuid::Uuid;

use super::invites::workspace_id;
use super::send::{Posted, published};
use super::{Error, MALFORMED, Workspaces, channel_list, unavailable};

/// How one person's sidebar of one workspace is made up.
pub(super) struct Listing {
    list: ChannelList,
    default: Option<Uuid>,
    public: HashSet<Uuid>,
    /// A JOINED list's joined channels (empty for an ALL list).
    joined: HashSet<Uuid>,
    /// An ALL list's hidden channels (empty for a JOINED list).
    hidden: HashSet<Uuid>,
    /// How many people joined each public channel (a JOINED list).
    counts: HashMap<Uuid, i64>,
    /// The private channels the person is in by their access list (by
    /// name or a role; not by managing every channel).
    mine: HashSet<Uuid>,
    /// How many people each private channel has by its access list.
    people: HashMap<Uuid, i64>,
    everyone: u32,
}

impl Listing {
    pub(super) fn is_private(&self, id: Uuid) -> bool {
        !self.public.contains(&id)
    }

    /// In a JOINED list by joining, or always (the default channel); a
    /// private one when its access list names them (or a role of theirs).
    fn joined(&self, id: Uuid) -> bool {
        self.list == ChannelList::Joined
            && (self.default == Some(id)
                || if self.is_private(id) {
                    self.mine.contains(&id)
                } else {
                    self.joined.contains(&id)
                })
    }

    fn hidden(&self, id: Uuid) -> bool {
        self.list == ChannelList::All && self.hidden.contains(&id)
    }

    /// Listed by `fetch_channels`.
    pub(super) fn in_sidebar(&self, id: Uuid) -> bool {
        self.list == ChannelList::All || self.joined(id)
    }

    /// Counted as unread: listed, and not hidden.
    pub(super) fn counts_unread(&self, id: Uuid) -> bool {
        self.in_sidebar(id) && !self.hidden(id)
    }

    /// How many people have it: a private channel, those its access list
    /// names (or a role of theirs); a JOINED list's public channel, those
    /// who joined; the default channel or an ALL list's public one,
    /// everyone.
    pub(super) fn member_count(&self, id: Uuid) -> u32 {
        if self.is_private(id) {
            self.people
                .get(&id)
                .and_then(|n| u32::try_from(*n).ok())
                .unwrap_or(0)
        } else if self.list == ChannelList::Joined && self.default != Some(id) {
            self.counts
                .get(&id)
                .and_then(|n| u32::try_from(*n).ok())
                .unwrap_or(0)
        } else {
            self.everyone
        }
    }

    /// A channel as `principal` sees it here, with `d`, their decision.
    pub(super) fn to_contract(&self, c: conversation::Channel, d: Decision) -> conv::Channel {
        let id = c.id;
        let mut channel = super::channels::to_contract_channel(
            c,
            self.member_count(id),
            self.is_private(id),
            (
                d.allows(ChannelPermission::Post),
                d.allows(ChannelPermission::MentionEveryone),
            ),
        );
        channel.joined = self.joined(id);
        channel.hidden = self.hidden(id);
        channel
    }
}

/// A join, leave or hide, and what came of it.
#[derive(Debug, Clone, PartialEq)]
pub struct SidebarChange {
    /// The channel as the person now sees it.
    pub channel: conv::Channel,
    /// Whether anything changed (the person's other sessions are told).
    pub changed: bool,
    /// "joined" in the channel, committed; the caller fans it out.
    pub posted: Option<Posted>,
}

impl Workspaces {
    /// How `principal`'s sidebar of `w` is made up. A few reads at once.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub(super) async fn listing(&self, principal: Uuid, w: &Workspace) -> Result<Listing, Error> {
        let list = channel_list(w.kind, w.channel_list.as_deref());
        let store = self.access.store();
        let (public, joined, hidden, mine, people) = tokio::join!(
            store.public_channels(w.id),
            async {
                if list == ChannelList::Joined {
                    self.conversation.joined(principal, w.id).await
                } else {
                    Ok(HashSet::new())
                }
            },
            async {
                if list == ChannelList::All {
                    self.conversation.hidden(principal, w.id).await
                } else {
                    Ok(HashSet::new())
                }
            },
            async {
                if list == ChannelList::Joined {
                    store.channels_of(w.id, principal).await
                } else {
                    Ok(HashSet::new())
                }
            },
            store.people_counts(w.id),
        );
        let public = public.map_err(unavailable)?;
        let counts = if list == ChannelList::Joined {
            let ids: Vec<Uuid> = public
                .iter()
                .copied()
                .filter(|id| Some(*id) != w.default_channel_id)
                .collect();
            self.conversation
                .joined_counts(&ids)
                .await
                .map_err(unavailable)?
        } else {
            HashMap::new()
        };
        Ok(Listing {
            list,
            default: w.default_channel_id,
            public,
            joined: joined.map_err(unavailable)?,
            hidden: hidden.map_err(unavailable)?,
            counts,
            mine: mine.map_err(unavailable)?,
            people: people.map_err(unavailable)?,
            everyone: u32::try_from(w.member_count).unwrap_or(0),
        })
    }

    /// The channels of `w` whose unread counts for `principal`: those they
    /// can see that their sidebar lists and that aren't hidden.
    ///
    /// # Errors
    /// `Unavailable` when a module fails.
    pub(super) async fn unread_channels(
        &self,
        principal: Uuid,
        w: &Workspace,
    ) -> Result<Vec<conversation::Channel>, Error> {
        let (seen, listing) = tokio::join!(
            self.seen_channels(principal, w.id),
            self.listing(principal, w)
        );
        let listing = listing?;
        Ok(seen?
            .into_iter()
            .map(|(c, _)| c)
            .filter(|c| listing.counts_unread(c.id))
            .collect())
    }

    /// Every channel of `asked.workspace_id` the caller can see whose name
    /// holds `asked.query`, by name, each saying whether they joined or hid
    /// it.
    ///
    /// # Errors
    /// `Forbidden` for someone who isn't a member; `Invalid` for a long
    /// query; `Unavailable` when a module fails.
    pub async fn browse_channels(
        &self,
        principal: Uuid,
        asked: &contract::BrowseChannels,
    ) -> Result<contract::BrowsedChannels, Error> {
        let ws = workspace_id(&asked.workspace_id)?;
        let query = asked.query.trim().to_lowercase();
        if query.chars().count() > BROWSE_QUERY_MAX {
            return Err(Error::Invalid(contract::BROWSE_QUERY_TOO_LONG.into()));
        }
        let w = self.member(principal, ws).await?;
        let (seen, listing) = tokio::join!(
            self.seen_channels(principal, ws),
            self.listing(principal, &w)
        );
        let listing = listing?;
        let mut found: Vec<_> = seen?
            .into_iter()
            .filter(|(c, _)| query.is_empty() || c.name.contains(&query))
            .collect();
        found.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));
        found.truncate(BROWSE_MAX);
        Ok(contract::BrowsedChannels {
            workspace_id: ws.as_bytes().to_vec(),
            channels: found
                .into_iter()
                .map(|(c, d)| listing.to_contract(c, d))
                .collect(),
        })
    }

    /// The channel `raw` names when `principal` is a member of its
    /// workspace and can see it; "no such channel" otherwise (one answer).
    pub(super) async fn visible_channel(
        &self,
        principal: Uuid,
        raw: &[u8],
    ) -> Result<(conversation::Channel, Workspace, Decision), Error> {
        let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
        let none = || Error::NotFound(NO_SUCH_CHANNEL.into());
        let channel = self
            .conversation
            .channel(id)
            .await
            .map_err(unavailable)?
            .ok_or_else(none)?;
        let w = self
            .directory
            .membership(channel.workspace_id, principal)
            .await
            .map_err(unavailable)?
            .ok_or_else(none)?;
        let d = self
            .access
            .authorizer()
            .decide(
                principal,
                Resource::Channel {
                    workspace: Some(w.id),
                    channel: id,
                },
            )
            .await;
        if !d.allows(ChannelPermission::View) {
            return Err(none());
        }
        Ok((channel, w, d))
    }

    /// `principal` joins a channel of a team (a JOINED list); "joined" is
    /// posted in it. In already (the default channel, a private one, or
    /// joined before): nothing changes.
    ///
    /// # Errors
    /// `NotFound` for a channel they can't see; `Invalid` in a community
    /// (every channel is listed); `Unavailable` when a module fails.
    pub async fn join_channel(
        &self,
        principal: Uuid,
        asked: &contract::JoinChannel,
    ) -> Result<SidebarChange, Error> {
        let (channel, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        let listing = self.listing(principal, &w).await?;
        if listing.list != ChannelList::Joined {
            return Err(Error::Invalid(EVERY_CHANNEL_LISTED.into()));
        }
        let id = channel.id;
        if listing.is_private(id) && !listing.joined(id) {
            // Seen because they manage every channel: being in it is the
            // access list's (a manager adds them).
            return Err(Error::Invalid(contract::ASK_TO_BE_ADDED.into()));
        }
        if listing.joined(id) {
            return Ok(SidebarChange {
                channel: listing.to_contract(channel, d),
                changed: false,
                posted: None,
            });
        }
        // Sealed with the workspace's key, got before the transaction.
        let key = self.joined_key(w.id).await;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let new = Conversation::join_all_in(&mut tx, &[id], &[principal])
            .await
            .map_err(unavailable)?
            > 0;
        let written = match (new, key) {
            (true, Some(key)) => {
                self.write_joined(&mut tx, key, (w.id, id), principal)
                    .await?
            }
            _ => None,
        };
        tx.commit().await.map_err(unavailable)?;
        if written.is_some() {
            self.relay.committed();
        }
        if new {
            // Search reads their channels again (12.2).
            self.access.viewable_changed(principal, w.id);
        }
        let listing = self.listing(principal, &w).await?;
        if new {
            tracing::info!(channel = %id, member = %principal, "channel joined");
        }
        Ok(SidebarChange {
            channel: listing.to_contract(channel, d),
            changed: new,
            posted: written.map(published),
        })
    }

    /// `principal` leaves a channel: a team's public channel they joined,
    /// or a private channel they were added to by name (their own access
    /// entries go; access through a role stays). Not in it: nothing
    /// changes.
    ///
    /// # Errors
    /// `NotFound` for a channel they can't see; `Invalid` for the default
    /// channel, or a community's public channel (hide it instead);
    /// `Unavailable` when a module fails.
    pub async fn leave_channel(
        &self,
        principal: Uuid,
        asked: &contract::LeaveChannel,
    ) -> Result<SidebarChange, Error> {
        let (channel, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        let listing = self.listing(principal, &w).await?;
        let id = channel.id;
        if listing.default == Some(id) {
            return Err(Error::Invalid(DEFAULT_STAYS.into()));
        }
        let left = if listing.is_private(id) {
            let mut tx = self.pool.begin().await.map_err(unavailable)?;
            let changes = Store::remove_person_in(&mut tx, id, principal)
                .await
                .map_err(unavailable)?;
            let pending = outbox::record(&mut tx, w.id, &changes)
                .await
                .map_err(unavailable)?;
            tx.commit().await.map_err(unavailable)?;
            self.access.committed(&pending);
            !changes.is_empty()
        } else if listing.list == ChannelList::Joined {
            self.conversation
                .leave(id, principal)
                .await
                .map_err(unavailable)?
        } else {
            return Err(Error::Invalid(EVERY_CHANNEL_LISTED.into()));
        };
        let listing = self.listing(principal, &w).await?;
        if left {
            tracing::info!(channel = %id, member = %principal, "channel left");
        }
        Ok(SidebarChange {
            channel: listing.to_contract(channel, d),
            changed: left,
            posted: None,
        })
    }

    /// `principal` hides a channel of a community (an ALL list) from their
    /// sidebar, or shows it again.
    ///
    /// # Errors
    /// `NotFound` for a channel they can't see; `Invalid` in a team (leave
    /// instead) or for the default channel; `Unavailable` when a module
    /// fails.
    pub async fn hide_channel(
        &self,
        principal: Uuid,
        asked: &contract::HideChannel,
    ) -> Result<SidebarChange, Error> {
        let (channel, w, d) = self.visible_channel(principal, &asked.channel_id).await?;
        let list = channel_list(w.kind, w.channel_list.as_deref());
        if list != ChannelList::All {
            return Err(Error::Invalid(LEAVE_INSTEAD.into()));
        }
        if w.default_channel_id == Some(channel.id) {
            return Err(Error::Invalid(DEFAULT_STAYS.into()));
        }
        let changed = self
            .conversation
            .hide(principal, channel.id, asked.hidden)
            .await
            .map_err(unavailable)?;
        let listing = self.listing(principal, &w).await?;
        Ok(SidebarChange {
            channel: listing.to_contract(channel, d),
            changed,
            posted: None,
        })
    }

    /// In a joiner's transaction (`conn`): puts `principal` in `w`'s
    /// default channel (#general) and default channels that are still
    /// public, when it lists joined channels (a team). `public` is read
    /// before the transaction. The default channel gets its row too
    /// (12.2; see `default_joined.rs`).
    ///
    /// # Errors
    /// `Unavailable` when the database fails (the join fails with it).
    pub(super) async fn join_defaults_in(
        conn: &mut PgConnection,
        w: &Workspace,
        public: &HashSet<Uuid>,
        principal: Uuid,
    ) -> Result<(), Error> {
        if channel_list(w.kind, w.channel_list.as_deref()) != ChannelList::Joined {
            return Ok(());
        }
        let defaults: Vec<Uuid> = w
            .default_channel_id
            .iter()
            .chain(&w.default_channel_ids)
            .copied()
            .filter(|id| public.contains(id))
            .collect();
        Conversation::join_all_in(conn, &defaults, &[principal])
            .await
            .map_err(unavailable)?;
        Ok(())
    }
}

/// The name of slice 5.2's backfill in `access.backfills`.
const BACKFILL_5_2: &str = "5.2-joined-channels";

/// Slice 5.2's backfill (`kizuna migrate`, as the schema owner): teams made
/// before joined channels were kept had every channel in every sidebar, so
/// each one's active members join its public channels, once per workspace
/// (what people leave later is never put back). Teams made since start
/// from #general and the default channels. Returns the joins written.
///
/// # Errors
/// `Unavailable` when a module fails; workspaces already done stay done.
pub async fn backfill_joined(pool: &sqlx::PgPool) -> Result<u64, Error> {
    let began = Conversation::joining_began(pool)
        .await
        .map_err(unavailable)?;
    let directory = kizuna_module_directory::Directory::new(pool.clone());
    let mut written = 0;
    for workspace in directory
        .teams_made_before(&began)
        .await
        .map_err(unavailable)?
    {
        let members = directory.members(workspace).await.map_err(unavailable)?;
        let mut tx = pool.begin().await.map_err(unavailable)?;
        if kizuna_module_access::Store::first_backfill_in(&mut tx, BACKFILL_5_2, workspace)
            .await
            .map_err(unavailable)?
        {
            let public: Vec<Uuid> =
                kizuna_module_access::Store::public_channels_in(&mut tx, workspace)
                    .await
                    .map_err(unavailable)?
                    .into_iter()
                    .collect();
            let n = Conversation::join_all_in(&mut tx, &public, &members)
                .await
                .map_err(unavailable)?;
            tracing::info!(%workspace, joins = n, "5.2 backfill: joined channels");
            written += n;
        }
        tx.commit().await.map_err(unavailable)?;
    }
    Ok(written)
}

#[cfg(test)]
#[path = "joining_tests.rs"]
mod tests;
