//! A forum's grid (slice 9.5; docs/02 §9.34): its posts, pinned first,
//! then by the sort asked for (latest activity, newest, most replies,
//! most votes), with the tag filter "has any of these", a page at a time
//! after a cursor (the last post's pin, sort value and id).
//!
//! A fixed number of reads, each of the page's rows only: the posts with
//! their tags in the sort's order from its keyset index (conversation, one
//! statement; each post keeps its sort keys, docs/03 §5.4), then for the
//! page the threads' heads (messaging), the first messages with their
//! votes (one probe each), read and opened in one batch, and which the
//! caller follows.

use std::collections::HashMap;

use kizuna_contract_conversation::forums::{
    FORUM_PAGE_DEFAULT, FORUM_PAGE_MAX, FetchForumPosts, ForumCursor, ForumPosts, ForumSort,
    NO_SUCH_TAG, VOTE_EMOJI,
};
use kizuna_module_conversation::{PostAt, PostOrder};
use kizuna_module_messaging::ThreadHead;
use uuid::Uuid;

use super::forums::{post_to_contract, tag_to_contract};
use super::threads::summary;
use super::{Error, Workspaces, unavailable};

fn order(sort: ForumSort) -> PostOrder {
    match sort {
        ForumSort::Activity => PostOrder::Activity,
        ForumSort::Newest => PostOrder::Newest,
        ForumSort::Replies => PostOrder::Replies,
        ForumSort::Votes => PostOrder::Votes,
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
            Some(c) => Some(PostAt {
                pinned: c.pinned,
                key: c.key,
                id: Uuid::from_slice(&c.post_id)
                    .map_err(|_| Error::Invalid(super::MALFORMED.into()))?,
            }),
            None => None,
        };
        let limit = match asked.limit {
            0 => FORUM_PAGE_DEFAULT,
            n => n.min(FORUM_PAGE_MAX),
        } as usize;
        let (posts, forum_tags) = tokio::join!(
            self.conversation.posts_page(
                forum,
                &tags,
                order(sort),
                after,
                i64::try_from(limit + 1).unwrap_or(i64::MAX),
            ),
            self.conversation.tags_of(forum),
        );
        let mut posts = posts.map_err(unavailable)?;
        let forum_tags = forum_tags.map_err(unavailable)?;
        let more = posts.len() > limit;
        posts.truncate(limit);
        let ids: Vec<Uuid> = posts.iter().map(|(p, _)| p.thread.id).collect();
        let (heads, votes, following) = tokio::join!(
            self.messaging.thread_heads(&ids),
            self.firsts(&ids),
            self.conversation.followed_among(principal, &ids),
        );
        let mut heads: HashMap<Uuid, ThreadHead> = heads
            .map_err(unavailable)?
            .into_iter()
            .map(|h| (h.thread, h))
            .collect();
        let votes = votes?;
        let following = following.map_err(unavailable)?;
        let wanted: Vec<(Uuid, Uuid)> = ids
            .iter()
            .filter_map(|id| Some((*id, votes.get(id)?.0)))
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
        let next = posts.last().filter(|_| more).map(|(_, at)| ForumCursor {
            pinned: at.pinned,
            key: at.key,
            post_id: super::messages::bytes(at.id),
        });
        Ok(ForumPosts {
            posts: posts
                .iter()
                .map(|(post, _)| {
                    let t = &post.thread;
                    let s = summary((t.id, t.parent, None), heads.remove(&t.id).as_ref());
                    post_to_contract(
                        post,
                        &s,
                        votes.get(&t.id).map_or(0, |v| v.1),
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

#[cfg(test)]
#[path = "forum_order_tests.rs"]
mod forum_order_tests;
