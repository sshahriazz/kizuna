//! Forums (slice 9.5): each forum's posts as shown (one sort, maybe a tag
//! filter), a page at a time, and its tags.
//!
//! - Fetched (`conversation.fetch_forum_posts`) when a forum is opened;
//!   another sort or filter starts over, and a fetch still on its way is
//!   superseded. Every forum asked for is fetched again (its first page) on
//!   every signed-in connection not resumed.
//! - Tags set (the answer, or `conversation.forum_tags_updated`) replace
//!   the forum's; a tag gone comes off its posts.
//! - A post changed (the answer, or `conversation.forum_post_updated`)
//!   changes in place and moves if its pin did; one that no longer has the
//!   filter's tags goes.
//! - A post made (`conversation.thread_created`) shows where the order
//!   puts it, if that is among the posts loaded.
//! - Signing out or in forgets them; an archived forum is forgotten.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ConversationReply, ForumCursor, ForumPost,
    ForumPostUpdated, ForumQuery, ForumTag, ForumTags, Push, Reply,
};

/// One forum as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Forum {
    /// The sort and filter shown (its `after` and `limit` unused).
    query: ForumQuery,
    posts: Vec<ForumPost>,
    tags: Vec<ForumTag>,
    /// Where the next page starts; `None`: no more.
    next: Option<ForumCursor>,
    loaded: bool,
    /// The fetch on its way, if any, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    /// The last fetch failed (the posts are as they were before).
    error: Option<String>,
    /// The fetch that failed asked for the next page (else the first).
    failed_next: bool,
}

impl Forum {
    /// Whether `post` shows under the filter.
    fn shows(&self, post: &ForumPost) -> bool {
        self.query.tags.is_empty() || post.tags.iter().any(|t| self.query.tags.contains(t))
    }

    /// In the order the server pages them.
    fn sort(&mut self) {
        let sort = self.query.sort;
        self.posts
            .sort_by_key(|p| std::cmp::Reverse(p.cursor(sort).order()));
    }

    fn tags_now(&mut self, now: &ForumTags) {
        self.tags.clone_from(&now.tags);
        let kept: Vec<_> = now.tags.iter().map(|t| t.id).collect();
        for post in &mut self.posts {
            post.tags.retain(|t| kept.contains(t));
        }
        self.posts.retain(|p| {
            self.query.tags.is_empty() || p.tags.iter().any(|t| self.query.tags.contains(t))
        });
    }

    fn post_now(&mut self, now: &ForumPostUpdated) {
        let Some(post) = self.posts.iter_mut().find(|p| p.thread.id == now.post) else {
            return;
        };
        post.title.clone_from(&now.title);
        post.tags.clone_from(&now.tags);
        post.pinned_at_ms = now.pinned_at_ms;
        let filter = self.query.tags.clone();
        self.posts
            .retain(|p| filter.is_empty() || p.tags.iter().any(|t| filter.contains(t)));
        self.sort();
    }

    /// A post made: shown if the order puts it among those loaded.
    fn made(&mut self, post: &ForumPost) {
        if !self.loaded
            || !self.shows(post)
            || self.posts.iter().any(|p| p.thread.id == post.thread.id)
        {
            return;
        }
        let sort = self.query.sort;
        let order = post.cursor(sort).order();
        let loaded_past = self
            .posts
            .last()
            .is_some_and(|last| order > last.cursor(sort).order());
        if self.next.is_none() || loaded_past {
            self.posts.push(post.clone());
            self.sort();
        }
    }
}

/// The forums store: by forum channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Forums {
    by_forum: BTreeMap<ChannelId, Forum>,
}

impl Forums {
    /// `forum`'s posts as shown, in order.
    #[must_use]
    pub fn posts(&self, forum: ChannelId) -> &[ForumPost] {
        self.by_forum.get(&forum).map_or(&[], |f| &f.posts)
    }

    /// Post `post` (its thread's channel), in whichever forum shows it.
    #[must_use]
    pub fn post(&self, post: ChannelId) -> Option<&ForumPost> {
        self.by_forum
            .values()
            .find_map(|f| f.posts.iter().find(|p| p.thread.id == post))
    }

    /// `forum`'s tags, in order.
    #[must_use]
    pub fn tags(&self, forum: ChannelId) -> &[ForumTag] {
        self.by_forum.get(&forum).map_or(&[], |f| &f.tags)
    }

    /// The sort and filter shown for `forum`, once asked for.
    #[must_use]
    pub fn query(&self, forum: ChannelId) -> Option<&ForumQuery> {
        self.by_forum.get(&forum).map(|f| &f.query)
    }

    /// The server has answered a fetch of `forum` since signing in (or
    /// since its sort or filter changed).
    #[must_use]
    pub fn loaded(&self, forum: ChannelId) -> bool {
        self.by_forum.get(&forum).is_some_and(|f| f.loaded)
    }

    /// A fetch of `forum` is on its way.
    #[must_use]
    pub fn fetching(&self, forum: ChannelId) -> bool {
        self.by_forum
            .get(&forum)
            .is_some_and(|f| f.fetching.is_some())
    }

    /// A fetch of `forum`'s next page is on its way (not its first page
    /// again, as after reconnecting).
    #[must_use]
    pub fn fetching_next(&self, forum: ChannelId) -> bool {
        self.by_forum
            .get(&forum)
            .is_some_and(|f| f.fetching.is_some_and(|(_, next)| next))
    }

    /// The last fetch of `forum` failed asking for the next page (its Try
    /// again asks for that page; else for the first again).
    #[must_use]
    pub fn failed_next(&self, forum: ChannelId) -> bool {
        self.by_forum
            .get(&forum)
            .is_some_and(|f| f.error.is_some() && f.failed_next)
    }

    /// Why the last fetch of `forum` failed, if it did.
    #[must_use]
    pub fn error(&self, forum: ChannelId) -> Option<&str> {
        self.by_forum.get(&forum)?.error.as_deref()
    }

    /// The forums asked for so far (fetched again on reconnecting).
    pub fn forums(&self) -> impl Iterator<Item = ChannelId> {
        self.by_forum.keys().copied()
    }

    /// The first page of `forum` as shown.
    #[must_use]
    pub fn first_page(&self, forum: ChannelId) -> Option<ForumQuery> {
        self.query(forum).map(|q| ForumQuery {
            after: None,
            limit: 0,
            ..q.clone()
        })
    }

    /// The next page of `forum`, when there is more.
    #[must_use]
    pub fn next_page(&self, forum: ChannelId) -> Option<ForumQuery> {
        let f = self.by_forum.get(&forum)?;
        let after = f.next?;
        Some(ForumQuery {
            after: Some(after),
            limit: 0,
            ..f.query.clone()
        })
    }

    /// Fetch `id` went for `query`; true if loading starts to show. A first
    /// page in another sort or filter starts over.
    pub fn asked(&mut self, id: CommandId, query: &ForumQuery) -> bool {
        let next = query.after.is_some();
        let shown = ForumQuery {
            after: None,
            limit: 0,
            ..query.clone()
        };
        let forum = self.by_forum.entry(query.forum).or_insert_with(|| Forum {
            query: shown.clone(),
            posts: Vec::new(),
            tags: Vec::new(),
            next: None,
            loaded: false,
            fetching: None,
            error: None,
            failed_next: false,
        });
        if !next && forum.query != shown {
            forum.query = shown;
            forum.posts.clear();
            forum.next = None;
            forum.loaded = false;
        }
        forum.fetching.replace((id, next)).is_none()
    }

    /// Forgets `forum` (archived): true if anything was known of it.
    pub fn forget(&mut self, forum: ChannelId) -> bool {
        self.by_forum.remove(&forum).is_some()
    }

    /// Forgets everything (signed out, or someone else signed in); the
    /// forums that had anything.
    pub fn clear(&mut self) -> Vec<ChannelId> {
        std::mem::take(&mut self.by_forum).into_keys().collect()
    }

    /// The server's answer to command `id`; the forum it changed, if any.
    pub fn replied(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
    ) -> Option<ChannelId> {
        if let Some((forum, f)) = self
            .by_forum
            .iter_mut()
            .find(|(_, f)| f.fetching.is_some_and(|(asked, _)| asked == id))
        {
            // Answered: no longer loading, whatever it says.
            let next = f.fetching.take().is_some_and(|(_, next)| next);
            match result {
                Ok(Reply::Conversation(ConversationReply::ForumPosts(page))) => {
                    if !next {
                        f.posts.clear();
                    }
                    for post in &page.posts {
                        f.posts.retain(|p| p.thread.id != post.thread.id);
                        f.posts.push(post.clone());
                    }
                    f.tags.clone_from(&page.tags);
                    f.next = page.next;
                    f.loaded = true;
                    f.error = None;
                }
                Err(e) => {
                    f.error = Some(e.message().to_owned());
                    f.failed_next = next;
                }
                Ok(_) => {}
            }
            return Some(*forum);
        }
        match result {
            Ok(Reply::Conversation(ConversationReply::ForumTags(now))) => self.tags_now(now),
            Ok(Reply::Conversation(ConversationReply::ForumPostUpdated(now))) => self.post_now(now),
            _ => None,
        }
    }

    /// Something the server pushed; the forum it changed, if any.
    pub fn pushed(&mut self, push: &Push) -> Option<ChannelId> {
        match push {
            Push::ForumTagsUpdated(now) => self.tags_now(now),
            Push::ForumPostUpdated(now) => self.post_now(now),
            Push::ForumPostCreated(post) => {
                let forum = post.thread.channel;
                let f = self.by_forum.get_mut(&forum)?;
                let before = f.posts.len();
                f.made(post);
                (f.posts.len() != before).then_some(forum)
            }
            _ => None,
        }
    }

    fn tags_now(&mut self, now: &ForumTags) -> Option<ChannelId> {
        let f = self.by_forum.get_mut(&now.forum)?;
        let before = f.clone();
        f.tags_now(now);
        (*f != before).then_some(now.forum)
    }

    fn post_now(&mut self, now: &ForumPostUpdated) -> Option<ChannelId> {
        let f = self.by_forum.get_mut(&now.forum)?;
        let before = f.clone();
        f.post_now(now);
        (*f != before).then_some(now.forum)
    }
}

#[cfg(test)]
mod tests;
