//! Forums (slice 9.5; docs/02 §9.34): posts, tags and pins. A post is a
//! thread of the forum with a title and some of its tags, made by its
//! first message (`messaging.send_message` with `new_post`, in the send's
//! transaction: [`Workspaces::send_message_once`] calls
//! [`Workspaces::make_post_in`]); its replies are sends to it, as in any
//! thread, and it has the forum's permissions (SpiceDB `parent`). The
//! grid is [`super::forum_posts`].
//!
//! - **Tags** ([`Workspaces::set_forum_tags`]): the forum's whole list,
//!   in order, by whoever manages the forum; a tag left out comes off its
//!   posts.
//! - **A post's title and tags** ([`Workspaces::update_forum_post`]): its
//!   author or whoever manages the forum; its pin, only the latter.

use kizuna_contract_authz::ChannelPermission;
use kizuna_contract_conversation::forums::{
    self as contract, CANT_CHANGE_POST, ForumPost, ForumPostUpdated, ForumTag, ForumTags,
    NO_MANAGE_FORUM, NO_SUCH_FORUM, NO_SUCH_POST, NO_SUCH_TAG, NOT_A_FORUM, POST_TAGS_MAX,
    START_A_POST, TAG_TAKEN, TOO_MANY_POST_TAGS, TOO_MANY_TAGS, ThreadCreated,
};
use kizuna_contract_conversation::{ChannelKind, LastMessage};
use kizuna_contract_messaging as messaging;
use kizuna_contract_messaging::threads::ThreadSummary;
use kizuna_module_access::{Change, Pending, Resource, outbox};
use kizuna_module_conversation::{
    Conversation, ForumError, NewPost, Post, PostChange, Tag, Thread, WantedTag,
};
use sqlx::PgConnection;
use uuid::Uuid;

use super::messages::bytes;
use super::threads::to_contract;
use super::{Error, MALFORMED, Workspaces, unavailable};

/// A new post as asked for, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AskedPost {
    pub title: String,
    pub tags: Vec<Uuid>,
}

fn id(raw: &[u8]) -> Result<Uuid, Error> {
    Uuid::from_slice(raw).map_err(|_| Error::Invalid(MALFORMED.into()))
}

/// Tag ids from the wire: each once, at most a post's worth.
fn post_tags(raw: &[Vec<u8>]) -> Result<Vec<Uuid>, Error> {
    let mut tags = raw
        .iter()
        .map(|t| Uuid::from_slice(t).map_err(|_| Error::Invalid(NO_SUCH_TAG.into())))
        .collect::<Result<Vec<_>, _>>()?;
    tags.sort_unstable();
    tags.dedup();
    if tags.len() > POST_TAGS_MAX {
        return Err(Error::Invalid(TOO_MANY_POST_TAGS.into()));
    }
    Ok(tags)
}

/// `asked`'s new post, if it makes one.
///
/// # Errors
/// `Invalid` for a bad title or tags.
pub(super) fn asked_post(asked: &messaging::SendMessage) -> Result<Option<AskedPost>, Error> {
    let Some(new) = &asked.new_post else {
        return Ok(None);
    };
    Ok(Some(AskedPost {
        title: contract::post_title(&new.title).map_err(|why| Error::Invalid(why.into()))?,
        tags: post_tags(&new.tag_ids)?,
    }))
}

fn forum_error(e: ForumError) -> Error {
    match e {
        ForumError::NoSuchTag => Error::Invalid(NO_SUCH_TAG.into()),
        ForumError::TagTaken => Error::Invalid(TAG_TAKEN.into()),
        ForumError::Database(e) => unavailable(e),
    }
}

pub(super) fn tag_to_contract(forum: Uuid, t: &Tag) -> ForumTag {
    ForumTag {
        id: bytes(t.id),
        channel_id: bytes(forum),
        name: t.name.clone(),
        emoji: t.emoji.clone(),
        position: t.position,
    }
}

fn updated(post: &Post) -> ForumPostUpdated {
    ForumPostUpdated {
        channel_id: bytes(post.thread.parent),
        post_id: bytes(post.thread.id),
        title: post.title.clone(),
        tag_ids: post.tags.iter().map(|t| bytes(*t)).collect(),
        pinned_at_ms: post.pinned_at_ms.unwrap_or(0),
    }
}

/// A post as the grid shows it, from its parts (`first`: its first
/// message, opened).
pub(super) fn post_to_contract(
    post: &Post,
    summary: &ThreadSummary,
    votes: i64,
    first: Option<LastMessage>,
    following: bool,
) -> ForumPost {
    ForumPost {
        thread: Some(to_contract(&post.thread, following)),
        title: post.title.clone(),
        tag_ids: post.tags.iter().map(|t| bytes(*t)).collect(),
        pinned_at_ms: post.pinned_at_ms.unwrap_or(0),
        reply_count: summary.reply_count.saturating_sub(1),
        last_activity_ms: if summary.last_reply_at_ms > 0 {
            summary.last_reply_at_ms
        } else {
            post.thread.created_at_ms
        },
        votes: u32::try_from(votes).unwrap_or(0),
        recent_author_ids: summary.recent_author_ids.clone(),
        last_message_seq: summary.last_message_seq,
        first,
    }
}

/// The event for a post just made by its first message `first`.
pub(super) fn created(
    thread: &Thread,
    asked: &AskedPost,
    summary: &ThreadSummary,
    first: &messaging::ChatMessage,
) -> ThreadCreated {
    let post = Post {
        thread: thread.clone(),
        title: asked.title.clone(),
        tags: asked.tags.clone(),
        pinned_at_ms: None,
    };
    let first = super::dms::last_message(first.clone());
    ThreadCreated {
        post: Some(post_to_contract(&post, summary, 0, Some(first), false)),
    }
}

impl Workspaces {
    /// Whether a send to `channel` (in the place cache now) may go: a
    /// forum takes only new posts, and only a forum takes them.
    ///
    /// # Errors
    /// `Invalid` (`START_A_POST`, `NOT_A_FORUM`).
    pub(super) fn check_forum(&self, channel: Uuid, new_post: bool) -> Result<(), Error> {
        match (self.is_forum(channel), new_post) {
            (true, false) => Err(Error::Invalid(START_A_POST.into())),
            (false, true) => Err(Error::Invalid(NOT_A_FORUM.into())),
            _ => Ok(()),
        }
    }

    /// Makes `asked` as post `id` of `forum` by `by` in the send's
    /// transaction (`conn`), its parent fact in the authz outbox: the
    /// thread, and what to tell the relay after the commit.
    ///
    /// # Errors
    /// `Invalid` (`NOT_A_FORUM`, `NO_SUCH_TAG`); `Unavailable` when a
    /// module fails.
    pub(super) async fn make_post_in(
        conn: &mut PgConnection,
        forum: Uuid,
        asked: &AskedPost,
        (id, by): (Uuid, Uuid),
    ) -> Result<(Thread, Pending), Error> {
        let workspace = Conversation::forum_in(conn, forum)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::Invalid(NOT_A_FORUM.into()))?;
        let new = NewPost {
            id,
            forum,
            workspace,
            title: asked.title.clone(),
            tags: asked.tags.clone(),
            by,
        };
        let (thread, fact) = Conversation::create_post_in(conn, &new)
            .await
            .map_err(forum_error)?;
        let pending = outbox::record(conn, workspace, &[Change::touch(fact)])
            .await
            .map_err(unavailable)?;
        Ok((thread, pending))
    }

    /// Forum `raw` if `principal` sees it: its id and workspace, and
    /// whether they manage it.
    pub(super) async fn forum_seen(
        &self,
        principal: Uuid,
        raw: &[u8],
    ) -> Result<(Uuid, Uuid, bool), Error> {
        let none = || Error::NotFound(NO_SUCH_FORUM.into());
        let (c, w, d) = self
            .visible_channel(principal, raw)
            .await
            .map_err(|e| match e {
                Error::NotFound(_) => none(),
                other => other,
            })?;
        if c.kind != ChannelKind::Forum {
            return Err(none());
        }
        Ok((c.id, w.id, d.allows(ChannelPermission::Manage)))
    }

    /// Replaces forum `asked.channel_id`'s tags (`principal` manages it):
    /// the tags now, whether they changed, and the forum's workspace.
    ///
    /// # Errors
    /// `Invalid` for a bad name, two of one name, too many, or a tag not
    /// the forum's; `NotFound` (`NO_SUCH_FORUM`); `Forbidden`
    /// (`NO_MANAGE_FORUM`); `Unavailable` when a module fails.
    pub async fn set_forum_tags(
        &self,
        principal: Uuid,
        asked: &contract::SetForumTags,
    ) -> Result<(ForumTags, bool, Uuid), Error> {
        let (forum, workspace, manages) = self.forum_seen(principal, &asked.channel_id).await?;
        if !manages {
            return Err(Error::Forbidden(NO_MANAGE_FORUM));
        }
        if asked.tags.len() > contract::FORUM_TAGS_MAX {
            return Err(Error::Invalid(TOO_MANY_TAGS.into()));
        }
        let mut wanted = Vec::with_capacity(asked.tags.len());
        for t in &asked.tags {
            let (name, emoji) =
                contract::tag(&t.name, &t.emoji).map_err(|why| Error::Invalid(why.into()))?;
            let id = if t.id.is_empty() {
                None
            } else {
                Some(Uuid::from_slice(&t.id).map_err(|_| Error::Invalid(NO_SUCH_TAG.into()))?)
            };
            wanted.push(WantedTag { id, name, emoji });
        }
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        Conversation::forum_in(&mut tx, forum)
            .await
            .map_err(unavailable)?
            .ok_or_else(|| Error::NotFound(NO_SUCH_FORUM.into()))?;
        let (tags, changed) = Conversation::set_tags_in(&mut tx, forum, &wanted)
            .await
            .map_err(forum_error)?;
        tx.commit().await.map_err(unavailable)?;
        if changed {
            tracing::info!(forum = %forum, by = %principal, tags = tags.len(), "forum tags set");
        }
        Ok((
            ForumTags {
                channel_id: bytes(forum),
                tags: tags.iter().map(|t| tag_to_contract(forum, t)).collect(),
            },
            changed,
            workspace,
        ))
    }

    /// Changes post `asked.post_id`'s title or tags (its author, or who
    /// manages the forum) or pin (who manages the forum): the post now,
    /// whether it changed, and the forum's workspace.
    ///
    /// # Errors
    /// `Invalid` for a bad title or tags; `NotFound` (`NO_SUCH_POST`);
    /// `Forbidden` (`CANT_CHANGE_POST`); `Unavailable` when a module
    /// fails.
    pub async fn update_forum_post(
        &self,
        principal: Uuid,
        asked: &contract::UpdateForumPost,
    ) -> Result<(ForumPostUpdated, bool, Uuid), Error> {
        let post_id = id(&asked.post_id)?;
        let none = || Error::NotFound(NO_SUCH_POST.into());
        let change = PostChange {
            title: asked
                .title
                .as_deref()
                .map(contract::post_title)
                .transpose()
                .map_err(|why| Error::Invalid(why.into()))?,
            tags: asked.tags.as_ref().map(|t| post_tags(&t.ids)).transpose()?,
            pinned: asked.pinned,
        };
        let mut tx = self.pool.begin().await.map_err(unavailable)?;
        let post = Conversation::post_in(&mut tx, post_id)
            .await
            .map_err(unavailable)?
            .ok_or_else(none)?;
        let workspace = post.thread.workspace.ok_or_else(none)?;
        let d = self
            .access
            .authorizer()
            .decide(
                principal,
                Resource::Channel {
                    workspace: Some(workspace),
                    channel: post.thread.parent,
                },
            )
            .await;
        if !d.allows(ChannelPermission::View) {
            return Err(none());
        }
        let manages = d.allows(ChannelPermission::Manage);
        let author = post.thread.created_by == principal;
        let edits = change.title.is_some() || change.tags.is_some();
        if (edits && !(author || manages)) || (change.pinned.is_some() && !manages) {
            return Err(Error::Forbidden(CANT_CHANGE_POST));
        }
        let (now, changed) = Conversation::update_post_in(&mut tx, &post, &change)
            .await
            .map_err(forum_error)?;
        tx.commit().await.map_err(unavailable)?;
        if changed {
            tracing::info!(post = %post_id, by = %principal, "forum post changed");
        }
        Ok((updated(&now), changed, workspace))
    }
}

#[cfg(test)]
#[path = "forums_tests.rs"]
mod forums_tests;
