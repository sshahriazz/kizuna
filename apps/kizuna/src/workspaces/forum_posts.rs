//! A forum's grid (slice 9.5; docs/02 §9.34): its posts, pinned first,
//! then by the sort asked for (latest activity, newest, most replies,
//! most votes), with the tag filter "has any of these", a page at a time
//! after a cursor (the last post's pin, sort value and id).
//!
//! A fixed number of reads whatever the forum's size: the posts with
//! their tags (conversation, one statement), the threads' heads
//! (messaging, one), the votes (👍 on each post's first message, one
//! probe each; only for every post when sorting by votes, else for the
//! page), and the page's first messages read and opened in one batch.
//! Sorting is in memory over the forum's posts (fine for thousands; a
//! stored sort key would replace it for far bigger forums).

use std::collections::HashMap;

use kizuna_contract_conversation::forums::{
    FORUM_PAGE_DEFAULT, FORUM_PAGE_MAX, FetchForumPosts, ForumCursor, ForumPosts, ForumSort,
    NO_SUCH_TAG, VOTE_EMOJI,
};
use kizuna_module_conversation::Post;
use kizuna_module_messaging::ThreadHead;
use uuid::Uuid;

use super::forums::{post_to_contract, tag_to_contract};
use super::threads::summary;
use super::{Error, Workspaces, unavailable};

/// A post with what it is sorted by.
struct Row {
    post: Post,
    head: Option<ThreadHead>,
    votes: i64,
}

impl Row {
    /// Its place in `sort`'s order: pinned first, then the sort's value,
    /// then the newest id (all descending).
    fn key(&self, sort: ForumSort) -> (bool, i64, Uuid) {
        let value = match sort {
            ForumSort::Activity => self
                .head
                .as_ref()
                .and_then(|h| h.last_message_id)
                .map_or(self.post.thread.created_at_ms, super::messages::created_ms),
            ForumSort::Newest => self.post.thread.created_at_ms,
            ForumSort::Replies => self
                .head
                .as_ref()
                .map_or(0, |h| i64::from(h.message_count).saturating_sub(1).max(0)),
            ForumSort::Votes => self.votes,
        };
        (self.post.pinned_at_ms.is_some(), value, self.post.thread.id)
    }
}

impl Workspaces {
    /// A page of forum `asked.channel_id`'s posts for `principal` (who
    /// sees it), with the forum's tags.
    ///
    /// # Errors
    /// `Invalid` for a malformed id or cursor; `NotFound`
    /// (`NO_SUCH_FORUM`); `Unavailable` when a module fails.
    pub async fn fetch_forum_posts(
        &self,
        principal: Uuid,
        asked: &FetchForumPosts,
    ) -> Result<ForumPosts, Error> {
        let (forum, _, _) = self.forum_seen(principal, &asked.channel_id).await?;
        let sort = ForumSort::try_from(asked.sort).unwrap_or(ForumSort::Activity);
        let tags = asked
            .tag_ids
            .iter()
            .map(|t| Uuid::from_slice(t).map_err(|_| Error::Invalid(NO_SUCH_TAG.into())))
            .collect::<Result<Vec<_>, _>>()?;
        let after = match &asked.after {
            Some(c) => Some((
                c.pinned,
                c.key,
                Uuid::from_slice(&c.post_id)
                    .map_err(|_| Error::Invalid(super::MALFORMED.into()))?,
            )),
            None => None,
        };
        let limit = match asked.limit {
            0 => FORUM_PAGE_DEFAULT,
            n => n.min(FORUM_PAGE_MAX),
        } as usize;
        let (posts, forum_tags) = tokio::join!(
            self.conversation.posts_of(forum, &tags),
            self.conversation.tags_of(forum),
        );
        let posts = posts.map_err(unavailable)?;
        let forum_tags = forum_tags.map_err(unavailable)?;
        let ids: Vec<Uuid> = posts.iter().map(|p| p.thread.id).collect();
        let mut heads: HashMap<Uuid, ThreadHead> = self
            .messaging
            .thread_heads(&ids)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.thread, h))
            .collect();
        // Every post's votes only when they order the page.
        let mut votes: HashMap<Uuid, (Uuid, i64)> = if sort == ForumSort::Votes {
            self.firsts(&ids).await?
        } else {
            HashMap::new()
        };
        let mut rows: Vec<Row> = posts
            .into_iter()
            .map(|post| {
                let id = post.thread.id;
                Row {
                    head: heads.remove(&id),
                    votes: votes.get(&id).map_or(0, |v| v.1),
                    post,
                }
            })
            .collect();
        rows.sort_unstable_by_key(|r| std::cmp::Reverse(r.key(sort)));
        if let Some(after) = after {
            rows.retain(|r| r.key(sort) < after);
        }
        let more = rows.len() > limit;
        rows.truncate(limit);
        if sort != ForumSort::Votes {
            let page: Vec<Uuid> = rows.iter().map(|r| r.post.thread.id).collect();
            votes = self.firsts(&page).await?;
            for r in &mut rows {
                r.votes = votes.get(&r.post.thread.id).map_or(0, |v| v.1);
            }
        }
        let wanted: Vec<(Uuid, Uuid)> = rows
            .iter()
            .filter_map(|r| Some((r.post.thread.id, votes.get(&r.post.thread.id)?.0)))
            .collect();
        let stored = self.messaging.quoted(&wanted).await.map_err(unavailable)?;
        let mut firsts: HashMap<Uuid, kizuna_contract_conversation::LastMessage> = self
            .open_all(stored)
            .await?
            .into_iter()
            .filter_map(|m| {
                Some((
                    Uuid::from_slice(&m.channel_id).ok()?,
                    super::dms::last_message(m),
                ))
            })
            .collect();
        let following = self
            .conversation
            .followed_among(
                principal,
                &rows.iter().map(|r| r.post.thread.id).collect::<Vec<_>>(),
            )
            .await
            .map_err(unavailable)?;
        let next = rows.last().filter(|_| more).map(|r| {
            let (pinned, key, id) = r.key(sort);
            ForumCursor {
                pinned,
                key,
                post_id: super::messages::bytes(id),
            }
        });
        Ok(ForumPosts {
            posts: rows
                .iter()
                .map(|r| {
                    let t = &r.post.thread;
                    let s = summary((t.id, t.parent, None), r.head.as_ref());
                    post_to_contract(
                        &r.post,
                        &s,
                        r.votes,
                        firsts.remove(&t.id),
                        following.contains(&t.id),
                    )
                })
                .collect(),
            tags: forum_tags
                .iter()
                .map(|t| tag_to_contract(forum, t))
                .collect(),
            next,
        })
    }

    /// Each of `posts`' first message and votes, by post.
    async fn firsts(&self, posts: &[Uuid]) -> Result<HashMap<Uuid, (Uuid, i64)>, Error> {
        Ok(self
            .messaging
            .firsts(posts, VOTE_EMOJI)
            .await
            .map_err(unavailable)?
            .into_iter()
            .map(|f| (f.thread, (f.id, f.reactions)))
            .collect())
    }
}
