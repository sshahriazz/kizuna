//! Forums (slice 9.5): a forum channel's posts are threads with a title
//! and some of the forum's tags. A post is made by its first message
//! (messaging's send, C22); votes are 👍 on it (messaging's reactions).

use kizuna_contract_conversation::forums as wire;

use super::{LastMessage, Thread, limits};
use crate::backend::{ChannelId, Id};

/// How the forum's grid is ordered (the contract's: the last message, the
/// newest post, replies, votes).
pub use wire::ForumSort;

/// A forum tag's id.
pub type ForumTagId = Id<ForumTag>;

/// One of a forum's tags (the catalog's `ForumTag`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumTag {
    pub id: ForumTagId,
    /// The forum.
    pub channel: ChannelId,
    /// At most [`limits::FORUM_TAG_NAME_MAX`] characters, one line; unique
    /// in the forum whatever its case.
    pub name: String,
    /// Empty: none.
    pub emoji: String,
    /// 0 first.
    pub position: i32,
}

/// A tag as the forum's managers set it (`conversation.set_forum_tags`):
/// one without an id is new; the order given is the forum's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagDraft {
    pub id: Option<ForumTagId>,
    pub name: String,
    pub emoji: String,
}

/// A forum's tags, whole, as the managers would set them: at most
/// [`limits::FORUM_TAGS_MAX`], each by the contract's rule, no two of one
/// name whatever its case.
///
/// # Errors
/// The first that breaks a rule, in the server's words.
pub fn check_tags(tags: &[TagDraft]) -> Result<(), &'static str> {
    if tags.len() > limits::FORUM_TAGS_MAX {
        return Err(limits::TOO_MANY_TAGS);
    }
    let mut names = Vec::with_capacity(tags.len());
    for t in tags {
        let (name, _) = wire::tag(&t.name, &t.emoji)?;
        let folded = name.to_lowercase();
        if names.contains(&folded) {
            return Err(limits::TAG_TAKEN);
        }
        names.push(folded);
    }
    Ok(())
}

/// A post as the forum's grid shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumPost {
    /// The post's thread (its `channel` is the forum; no root message).
    pub thread: Thread,
    pub title: String,
    /// Some of the forum's tags, in the forum's order.
    pub tags: Vec<ForumTagId>,
    /// `None`: not pinned (pinned posts list first).
    pub pinned_at_ms: Option<i64>,
    /// Replies (the first message isn't one).
    pub reply_count: u32,
    /// The last message, else when it was made.
    pub last_activity_ms: i64,
    /// 👍 on the first message.
    pub votes: u32,
    /// The last few writers, newest first.
    pub recent_authors: Vec<crate::backend::PersonId>,
    pub last_message_seq: u64,
    /// The first message, opened (the preview); `None` when gone.
    pub first: Option<LastMessage>,
}

/// Where a page of posts ended: the last post's place in the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForumCursor {
    pub pinned: bool,
    /// The sort's value for it (ms, a reply count or votes).
    pub key: i64,
    pub post: ChannelId,
}

impl ForumCursor {
    /// What posts are ordered by, largest first: pinned, then the sort's
    /// value, then the post.
    #[must_use]
    pub fn order(self) -> (bool, i64, ChannelId) {
        (self.pinned, self.key, self.post)
    }
}

impl ForumPost {
    /// Where this post is in `sort`'s order, as the server orders a
    /// forum's posts (largest [`ForumCursor::order`] first).
    #[must_use]
    pub fn cursor(&self, sort: ForumSort) -> ForumCursor {
        let key = match sort {
            ForumSort::Activity => self.last_activity_ms,
            ForumSort::Newest => self.thread.created_at_ms,
            ForumSort::Replies => i64::from(self.reply_count),
            ForumSort::Votes => i64::from(self.votes),
        };
        ForumCursor {
            pinned: self.pinned_at_ms.is_some(),
            key,
            post: self.thread.id,
        }
    }
}

/// Which posts `conversation.fetch_forum_posts` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumQuery {
    pub forum: ChannelId,
    pub sort: ForumSort,
    /// Posts with any of these tags; empty: all.
    pub tags: Vec<ForumTagId>,
    /// The previous page's next; `None`: the first page.
    pub after: Option<ForumCursor>,
    /// 0: the server's page; at most [`limits::FORUM_PAGE_MAX`].
    pub limit: u32,
}

impl ForumQuery {
    /// The first page of `forum`, by the last message, every post.
    #[must_use]
    pub fn first(forum: ChannelId) -> Self {
        Self {
            forum,
            sort: ForumSort::Activity,
            tags: Vec::new(),
            after: None,
            limit: 0,
        }
    }
}

/// A page of a forum's posts, with its tags.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ForumPage {
    pub posts: Vec<ForumPost>,
    /// The forum's tags, in order (every page).
    pub tags: Vec<ForumTag>,
    /// `None`: no more.
    pub next: Option<ForumCursor>,
}

/// A forum's tags, whole and in order (`conversation.forum_tags_updated`,
/// and the answer to setting them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumTags {
    pub forum: ChannelId,
    pub tags: Vec<ForumTag>,
}

/// A change to a post (`conversation.update_forum_post`): its title or
/// tags (its author, or a manager), or its pin (a manager). Unset stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumPostChange {
    pub post: ChannelId,
    pub title: Option<String>,
    /// The whole set (empty clears them).
    pub tags: Option<Vec<ForumTagId>>,
    pub pinned: Option<bool>,
}

impl ForumPostChange {
    /// A change to `post` that changes nothing yet.
    #[must_use]
    pub fn of(post: ChannelId) -> Self {
        Self {
            post,
            title: None,
            tags: None,
            pinned: None,
        }
    }

    /// Checked by the contract's rules.
    ///
    /// # Errors
    /// The title's rule, or [`limits::TOO_MANY_POST_TAGS`].
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(title) = &self.title {
            wire::post_title(title)?;
        }
        if self
            .tags
            .as_ref()
            .is_some_and(|t| t.len() > limits::POST_TAGS_MAX)
        {
            return Err(limits::TOO_MANY_POST_TAGS);
        }
        Ok(())
    }
}

/// A post changed (`conversation.forum_post_updated`, and the answer to
/// changing it): its title, tags and pin now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumPostUpdated {
    pub forum: ChannelId,
    pub post: ChannelId,
    pub title: String,
    pub tags: Vec<ForumTagId>,
    /// `None`: not pinned.
    pub pinned_at_ms: Option<i64>,
}
