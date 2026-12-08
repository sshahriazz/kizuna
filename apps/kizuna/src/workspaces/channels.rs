//! Channels and categories in the running server (slice 5.1; docs/03 §5.4,
//! docs/design/workspace-kinds.md): the app joins directory (who is in
//! the workspace, its settings), conversation (channels, categories) and
//! access (who may do what, the channel's access list, the authz outbox).
//!
//! - Fetching needs an active member. It lists the categories in order and
//!   the channels the caller can **see**, each checked through the decision
//!   cache (fail closed: SpiceDB down and nothing cached means not listed).
//! - Creating needs an active member first (`NOT_A_MEMBER`), then:
//!   refusals come in the order the apps check them (membership,
//!   permission, kind, private, name, topic, category, taken).
//! - Creating a channel needs `create_channels` (a team's members; a
//!   community's Admins); the channel, its access (everyone sees and posts,
//!   the creator manages) and its relationships commit in one transaction.
//! - Creating a category needs `manage_channels` (Admins).
//! - Who hears of it: every member who can see it (a channel), or every
//!   member (a category). The session sends it, but not to the creator's
//!   own connection, which has the reply.
//!
//! A private channel (5.2) is seen by its creator (who manages it), the
//! people it starts with (who post) and admins (who manage every channel);
//! its creator and people hear of it, not everyone. What each sidebar lists (a team's
//! joined channels, a community's all) is [`super::joining`]'s.

use futures_util::future::join_all;
use kizuna_contract_audit as audit;
use kizuna_contract_authz::{Capability, ChannelPermission};
use kizuna_contract_conversation::{self as conv, CREATABLE_KINDS, ChannelKind, TOPIC_MAX};
use kizuna_module_access::{Change, Resource, Store, outbox};
use kizuna_module_conversation::{self as conversation, Conversation, NewChannel};
use uuid::Uuid;

use super::audit_log::{self, Logged};
use super::invites::workspace_id;
use super::once::{self, Key};
use super::{Error, MALFORMED, Workspaces, channel_list, unavailable};

/// Something made, and who else should hear of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Made<T> {
    pub value: T,
    /// The workspace members who should hear of it (the creator included:
    /// their other devices hear it too). Nobody when replayed.
    pub audience: Vec<Uuid>,
    /// Answered from its idempotency key ([`super::once`]): made before,
    /// and nobody is told again.
    pub replayed: bool,
}

impl<T> Made<T> {
    fn again(value: T) -> Self {
        Self {
            value,
            audience: Vec::new(),
            replayed: true,
        }
    }
}

fn to_contract_category(c: conversation::Category) -> conv::Category {
    conv::Category {
        id: c.id.as_bytes().to_vec(),
        workspace_id: c.workspace_id.as_bytes().to_vec(),
        name: c.name,
        position: c.position,
    }
}

/// A channel as the contract carries it; what the person may do there and
/// how many see it are the caller's to say.
pub(super) fn to_contract_channel(
    c: conversation::Channel,
    member_count: u32,
    is_private: bool,
    (can_post, can_mention_everyone): (bool, bool),
) -> conv::Channel {
    conv::Channel {
        id: c.id.as_bytes().to_vec(),
        workspace_id: c.workspace_id.as_bytes().to_vec(),
        kind: c.kind.into(),
        category_id: c
            .category_id
            .map(|id| id.as_bytes().to_vec())
            .unwrap_or_default(),
        name: c.name,
        topic: c.topic,
        position: c.position,
        member_count,
        is_private,
        created_by: c.created_by.as_bytes().to_vec(),
        created_at_ms: c.created_at_ms,
        can_post,
        can_mention_everyone,
        // The caller's sidebar says (5.2, `joining::Listing`).
        joined: false,
        hidden: false,
        slowmode_seconds: u32::try_from(c.slowmode_seconds).unwrap_or(0),
    }
}

/// A channel kind as the log keeps it.
fn kind_name(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Unspecified | ChannelKind::Text => "text",
        ChannelKind::Announcement => "announcement",
        ChannelKind::Forum => "forum",
    }
}

impl Workspaces {
    /// `workspace` as `principal` sees it; refused unless they are an
    /// active member.
    pub(super) async fn member(
        &self,
        principal: Uuid,
        workspace: Uuid,
    ) -> Result<kizuna_module_directory::Workspace, Error> {
        self.directory
            .membership(workspace, principal)
            .await
            .map_err(unavailable)?
            .ok_or(Error::Forbidden(conv::NOT_A_MEMBER))
    }

    /// Whether `principal` may use `capability` in `workspace` (through the
    /// decision cache; fail closed).
    pub(super) async fn may(
        &self,
        principal: Uuid,
        workspace: Uuid,
        capability: Capability,
    ) -> bool {
        self.access
            .authorizer()
            .check(
                principal,
                kizuna_module_access::Question::Workspace {
                    workspace,
                    capability,
                },
            )
            .await
    }

    /// Who should hear of a new channel: the members who can see it. In
    /// 5.1 every channel is public (`private` is `None`), so every member;
    /// a private channel (5.2) is heard of only by those whose check says
    /// they can see it.
    async fn audience(&self, workspace: Uuid, private: Option<Uuid>) -> Vec<Uuid> {
        let members = match self.directory.members(workspace).await {
            Ok(m) => m,
            Err(e) => {
                // The channel is made; members find it on their next fetch.
                tracing::warn!(error = %e, %workspace, "members not readable: nobody told");
                return Vec::new();
            }
        };
        match private {
            None => members,
            Some(channel) => self.who_see(members, workspace, channel, true).await,
        }
    }

    /// Those of `members` who can see `channel`: all of them for a public
    /// one, else those whose check (decision cache; fail closed) says so.
    pub(super) async fn who_see(
        &self,
        members: Vec<Uuid>,
        workspace: Uuid,
        channel: Uuid,
        is_private: bool,
    ) -> Vec<Uuid> {
        if !is_private {
            return members;
        }
        let a = self.access.authorizer();
        let resource = Resource::Channel {
            workspace: Some(workspace),
            channel,
        };
        let decisions = join_all(members.iter().map(|m| a.decide(*m, resource))).await;
        members
            .into_iter()
            .zip(decisions)
            .filter(|(_, d)| d.allows(ChannelPermission::View))
            .map(|(m, _)| m)
            .collect()
    }

    /// The channels of `workspace` that `principal` can see, in order,
    /// each with their decision (one decision-cache lookup each).
    ///
    /// # Errors
    /// `Unavailable` when conversation fails.
    pub(super) async fn seen_channels(
        &self,
        principal: Uuid,
        ws: Uuid,
    ) -> Result<Vec<(conversation::Channel, kizuna_module_access::Decision)>, Error> {
        let channels = self.conversation.channels(ws).await.map_err(unavailable)?;
        let a = self.access.authorizer();
        let decisions = join_all(channels.iter().map(|c| {
            a.decide(
                principal,
                Resource::Channel {
                    workspace: Some(ws),
                    channel: c.id,
                },
            )
        }))
        .await;
        Ok(channels
            .into_iter()
            .zip(decisions)
            .filter(|(_, d)| d.allows(ChannelPermission::View))
            .collect())
    }

    /// The categories of `workspace` and the channels `principal` can see
    /// there, in order, with what they may do.
    ///
    /// # Errors
    /// `Forbidden` for someone who isn't a member; `Unavailable` when a
    /// module fails.
    pub async fn fetch_channels(
        &self,
        principal: Uuid,
        workspace: &[u8],
    ) -> Result<conv::Channels, Error> {
        let ws = workspace_id(workspace)?;
        let w = self.member(principal, ws).await?;
        let categories = self
            .conversation
            .categories(ws)
            .await
            .map_err(unavailable)?;
        let (seen, listing) = tokio::join!(
            self.seen_channels(principal, ws),
            self.listing(principal, &w)
        );
        let listing = listing?;
        let here = self
            .access
            .authorizer()
            .decide(principal, Resource::Workspace(ws))
            .await;
        let channels = seen?
            .into_iter()
            .filter(|(c, _)| listing.in_sidebar(c.id))
            .map(|(c, d)| listing.to_contract(c, d))
            .collect();
        Ok(conv::Channels {
            workspace_id: ws.as_bytes().to_vec(),
            categories: categories.into_iter().map(to_contract_category).collect(),
            channels,
            channel_list: channel_list(w.kind, w.channel_list.as_deref()).into(),
            may_create_channels: here.can(Capability::CreateChannels),
            may_create_categories: here.can(Capability::ManageChannels),
        })
    }

    /// [`Workspaces::create_channel_once`] without a key.
    #[cfg(test)]
    pub async fn create_channel(
        &self,
        principal: Uuid,
        asked: &conv::CreateChannel,
    ) -> Result<Made<conv::Channel>, Error> {
        self.create_channel_once(principal, asked, None).await
    }

    /// A new channel made by `principal`, who manages it; everyone in the
    /// workspace sees it and may post in it. Once for `key`
    /// ([`super::once`]): a retry answers the channel made, not "taken".
    ///
    /// # Errors
    /// `Forbidden` without create_channels; `Invalid` for a bad or taken
    /// name, a kind not offered yet, a private channel's people who aren't
    /// all members, a long topic or a key used for another command; `NotFound` for a category of
    /// another workspace; `Unavailable` when a module fails.
    pub async fn create_channel_once(
        &self,
        principal: Uuid,
        asked: &conv::CreateChannel,
        key: Option<Key>,
    ) -> Result<Made<conv::Channel>, Error> {
        const COMMAND: &str = conv::CREATE_CHANNEL;
        if let Some(made) = self.replay(principal, key, COMMAND).await? {
            return Ok(Made::again(made));
        }
        // Refusals in the order the apps check them: membership,
        // permission, kind, private, name, topic, category, taken.
        let ws = workspace_id(&asked.workspace_id)?;
        let w = self.member(principal, ws).await?;
        if !self.may(principal, ws, Capability::CreateChannels).await {
            return Err(Error::Forbidden(conv::NO_CHANNELS));
        }
        let kind = match ChannelKind::try_from(asked.kind) {
            Ok(ChannelKind::Unspecified) => ChannelKind::Text,
            Ok(kind) if CREATABLE_KINDS.contains(&kind) => kind,
            _ => return Err(Error::Invalid(conv::KIND_NOT_YET.into())),
        };
        // A private channel's first people: members of the workspace.
        let private = if asked.private {
            Some(self.first_people(principal, ws, &asked.member_ids).await?)
        } else {
            None
        };
        let name = conv::channel_name(&asked.name).map_err(|why| Error::Invalid(why.into()))?;
        let topic = asked.topic.trim();
        if topic.chars().count() > TOPIC_MAX {
            return Err(Error::Invalid(conv::TOPIC_TOO_LONG.into()));
        }
        let category = if asked.category_id.is_empty() {
            None
        } else {
            Some(
                Uuid::from_slice(&asked.category_id)
                    .map_err(|_| Error::Invalid(MALFORMED.into()))?,
            )
        };

        // Who hears of it, read first: every member (it's public), and how
        // many see it is part of the answer stored with the key. In a team
        // (a JOINED list) its creator is in it, and others join (5.2).
        // A private channel's (5.2): its creator and first people.
        let audience = match &private {
            Some(people) => people.clone(),
            None => self.audience(ws, None).await,
        };
        let joins = channel_list(w.kind, w.channel_list.as_deref()) == conv::ChannelList::Joined;
        let count = if joins && private.is_none() {
            1
        } else {
            u32::try_from(audience.len()).unwrap_or(u32::MAX)
        };

        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Some(made) = once::claimed(&mut tx, principal, key, COMMAND).await? {
            return Ok(Made::again(made));
        }
        let (channel, fact) = Conversation::create_channel(
            &mut tx,
            &NewChannel {
                workspace: ws,
                name: &name,
                kind,
                category,
                topic,
                by: principal,
            },
        )
        .await
        .map_err(|e| match e {
            conversation::Error::NameTaken => Error::Invalid(conv::channel_taken(&name)),
            conversation::Error::NoSuchCategory => Error::NotFound(conv::NO_SUCH_CATEGORY.into()),
            conversation::Error::Database(e) => Error::Unavailable(e),
        })?;
        let mut changes = vec![Change::touch(fact)];
        changes.extend(
            match &private {
                Some(people) => {
                    Store::new_private_channel(&mut tx, ws, channel.id, principal, people).await
                }
                None => Store::new_channel(&mut tx, ws, channel.id, principal).await,
            }
            .map_err(unavailable)?,
        );
        if joins && private.is_none() {
            Conversation::join_all_in(&mut tx, &[channel.id], &[principal])
                .await
                .map_err(unavailable)?;
        }
        Logged::new(ws, principal, audit::CHANNEL_CREATED)
            .on(audit_log::CHANNEL, channel.id, name.clone())
            .set("name", "", name.clone())
            .set("kind", "", kind_name(kind))
            .set("private", "", audit_log::flag(private.is_some()))
            .write(&mut tx)
            .await?;
        let pending = outbox::record(&mut tx, ws, &changes)
            .await
            .map_err(unavailable)?;
        let id = channel.id;
        // Its creator manages it, and the base role posts in it: the
        // answer is the same for the creator (the reply) and for everyone
        // else (the event).
        // mention_everyone differs (the creator manages it; a base-role
        // holder may not have it): false here, the real answer comes with
        // the next channel list.
        let mut value = to_contract_channel(channel, count, private.is_some(), (true, false));
        // The creator's answer; the event says false (others haven't
        // joined), and the creator's other sessions also hear they joined.
        value.joined = joins;
        once::recorded(&mut tx, principal, key, COMMAND, &value).await?;
        tx.commit().await.map_err(unavailable)?;
        self.access.committed(&pending);
        // Search finds it at once for those who have it (12.2).
        for who in private.as_deref().unwrap_or(&[principal]) {
            self.access.viewable_changed(*who, ws);
        }
        tracing::info!(workspace = %ws, channel = %id, by = %principal, "channel created");
        Ok(Made {
            value,
            audience,
            replayed: false,
        })
    }

    /// A private channel's first people: `principal` and the members of
    /// `ws` named (each once).
    ///
    /// # Errors
    /// `Invalid` for a malformed id, too many, or someone who isn't an
    /// active member; `Unavailable` when directory fails.
    async fn first_people(
        &self,
        principal: Uuid,
        ws: Uuid,
        named: &[Vec<u8>],
    ) -> Result<Vec<Uuid>, Error> {
        let mut people = vec![principal];
        for raw in named {
            let id = Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))?;
            if !people.contains(&id) {
                people.push(id);
            }
        }
        if people.len() > conv::PRIVATE_MEMBERS_MAX + 1 {
            return Err(Error::Invalid(conv::BAD_PRIVATE_MEMBERS.into()));
        }
        let members = self
            .directory
            .members_among(ws, &people)
            .await
            .map_err(unavailable)?;
        if members.len() != people.len() {
            return Err(Error::Invalid(conv::BAD_PRIVATE_MEMBERS.into()));
        }
        Ok(people)
    }

    /// [`Workspaces::create_category_once`] without a key.
    #[cfg(test)]
    pub async fn create_category(
        &self,
        principal: Uuid,
        asked: &conv::CreateCategory,
    ) -> Result<Made<conv::Category>, Error> {
        self.create_category_once(principal, asked, None).await
    }

    /// A new category at the end of `workspace`'s; once for `key`
    /// ([`super::once`]).
    ///
    /// # Errors
    /// `Forbidden` without manage_channels; `Invalid` for a bad or taken
    /// name or a key used for another command; `Unavailable` when a module
    /// fails.
    pub async fn create_category_once(
        &self,
        principal: Uuid,
        asked: &conv::CreateCategory,
        key: Option<Key>,
    ) -> Result<Made<conv::Category>, Error> {
        const COMMAND: &str = conv::CREATE_CATEGORY;
        if let Some(made) = self.replay(principal, key, COMMAND).await? {
            return Ok(Made::again(made));
        }
        let ws = workspace_id(&asked.workspace_id)?;
        self.member(principal, ws).await?;
        if !self.may(principal, ws, Capability::ManageChannels).await {
            return Err(Error::Forbidden(conv::NO_CATEGORIES));
        }
        let name = conv::category_name(&asked.name).map_err(|why| Error::Invalid(why.into()))?;
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        if let Some(made) = once::claimed(&mut tx, principal, key, COMMAND).await? {
            return Ok(Made::again(made));
        }
        let made = Conversation::create_category_in(&mut tx, ws, &name)
            .await
            .map_err(|e| match e {
                conversation::Error::NameTaken => Error::Invalid(conv::category_taken(&name)),
                other => Error::Unavailable(other.to_string()),
            })?;
        let value = to_contract_category(made);
        once::recorded(&mut tx, principal, key, COMMAND, &value).await?;
        tx.commit().await.map_err(unavailable)?;
        tracing::info!(workspace = %ws, name = %value.name, by = %principal, "category created");
        let audience = self.directory.members(ws).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, workspace = %ws, "members not readable: nobody told");
            Vec::new()
        });
        Ok(Made {
            value,
            audience,
            replayed: false,
        })
    }
}
