//! Forums (slice 9.5) on the wire: a forum's posts, its tags, and changes
//! to a post.

use kizuna_client_core::backend::{
    ChannelId, ConversationReply, ForumCursor, ForumPage, ForumPost, ForumPostChange,
    ForumPostUpdated, ForumQuery, ForumTag, ForumTags, IdError, Push, TagDraft,
};
use kizuna_contract_conversation::forums;
use kizuna_contract_envelope::{Any, Message as _};

use super::super::ids::{all, id, ids, optional_id, to_wire};
use super::super::{Fault, Request, decode};
use super::dms::last_message;
use super::threads::thread;

pub(super) fn fetch(query: &ForumQuery) -> Request {
    Request::new(
        forums::FETCH_FORUM_POSTS,
        &forums::FetchForumPosts {
            channel_id: query.forum.to_wire(),
            sort: query.sort.into(),
            tag_ids: to_wire(&query.tags),
            after: query.after.map(|c| forums::ForumCursor {
                pinned: c.pinned,
                key: c.key,
                post_id: c.post.to_wire(),
            }),
            limit: query.limit,
        },
    )
}

pub(super) fn set_tags(forum: ChannelId, tags: &[TagDraft]) -> Request {
    Request::new(
        forums::SET_FORUM_TAGS,
        &forums::SetForumTags {
            channel_id: forum.to_wire(),
            // In order; a tag without an id is new.
            tags: tags
                .iter()
                .map(|t| forums::ForumTag {
                    id: optional_id(t.id),
                    name: t.name.clone(),
                    emoji: t.emoji.clone(),
                    ..forums::ForumTag::default()
                })
                .collect(),
        },
    )
}

pub(super) fn update(change: &ForumPostChange) -> Request {
    Request::new(
        forums::UPDATE_FORUM_POST,
        &forums::UpdateForumPost {
            post_id: change.post.to_wire(),
            title: change.title.clone(),
            tags: change
                .tags
                .as_ref()
                .map(|t| forums::TagIds { ids: to_wire(t) }),
            pinned: change.pinned,
        },
    )
}

pub(super) fn page(any: &Any) -> Result<ConversationReply, Fault> {
    let page: forums::ForumPosts = decode(any, forums::FORUM_POSTS_TYPE)?;
    let mut posts = Vec::with_capacity(page.posts.len());
    for p in page.posts {
        posts.push(post(p)?.ok_or(Fault::NotUnderstood)?);
    }
    Ok(ConversationReply::ForumPosts(ForumPage {
        posts,
        tags: all(page.tags, tag)?,
        next: match page.next {
            Some(c) => Some(ForumCursor {
                pinned: c.pinned,
                key: c.key,
                post: id(&c.post_id)?,
            }),
            None => None,
        },
    }))
}

pub(super) fn tags(any: &Any) -> Result<ConversationReply, Fault> {
    let now: forums::ForumTags = decode(any, forums::FORUM_TAGS_TYPE)?;
    Ok(ConversationReply::ForumTags(forum_tags(now)?))
}

pub(super) fn updated(any: &Any) -> Result<ConversationReply, Fault> {
    let now: forums::ForumPostUpdated = decode(any, forums::FORUM_POST_UPDATED_TYPE)?;
    Ok(ConversationReply::ForumPostUpdated(post_updated(now)?))
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        forums::THREAD_CREATED => match forums::ThreadCreated::decode(payload) {
            Ok(made) => match made.post {
                Some(p) => post(p)?.map(|p| Push::ForumPostCreated(Box::new(p))),
                None => None,
            },
            Err(_) => None,
        },
        forums::FORUM_POST_UPDATED => forums::ForumPostUpdated::decode(payload)
            .ok()
            .map(post_updated)
            .transpose()?
            .map(Push::ForumPostUpdated),
        forums::FORUM_TAGS_UPDATED => forums::ForumTags::decode(payload)
            .ok()
            .map(forum_tags)
            .transpose()?
            .map(Push::ForumTagsUpdated),
        _ => None,
    })
}

/// A post as the app keeps it; `None` without its thread.
fn post(p: forums::ForumPost) -> Result<Option<ForumPost>, IdError> {
    let Some(t) = p.thread else {
        return Ok(None);
    };
    Ok(Some(ForumPost {
        thread: thread(t)?,
        title: p.title,
        tags: ids(&p.tag_ids)?,
        pinned_at_ms: (p.pinned_at_ms != 0).then_some(p.pinned_at_ms),
        reply_count: p.reply_count,
        last_activity_ms: p.last_activity_ms,
        votes: p.votes,
        recent_authors: ids(&p.recent_author_ids)?,
        last_message_seq: p.last_message_seq,
        first: p.first.map(last_message).transpose()?,
    }))
}

fn tag(t: forums::ForumTag) -> Result<ForumTag, IdError> {
    Ok(ForumTag {
        id: id(&t.id)?,
        channel: id(&t.channel_id)?,
        name: t.name,
        emoji: t.emoji,
        position: t.position,
    })
}

fn forum_tags(t: forums::ForumTags) -> Result<ForumTags, IdError> {
    Ok(ForumTags {
        forum: id(&t.channel_id)?,
        tags: all(t.tags, tag)?,
    })
}

fn post_updated(u: forums::ForumPostUpdated) -> Result<ForumPostUpdated, IdError> {
    Ok(ForumPostUpdated {
        forum: id(&u.channel_id)?,
        post: id(&u.post_id)?,
        title: u.title,
        tags: ids(&u.tag_ids)?,
        pinned_at_ms: (u.pinned_at_ms != 0).then_some(u.pinned_at_ms),
    })
}
