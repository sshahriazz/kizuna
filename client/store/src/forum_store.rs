//! Forums (slice 9.5): each forum's posts as shown (one sort, maybe a tag
//! filter), a page at a time, and its tags.
//!
//! - Fetched (`conversation.fetch_forum_posts`) when a forum is opened;
//!   another sort or filter starts over, and a fetch still on its way is
//!   superseded. Every forum asked for is fetched again (its first page) on
//!   every signed-in connection not resumed.
//! - The first page asked again (after reconnecting) keeps the pages under
//!   it when they still follow on from it, so what is on screen stays; else
//!   it starts over ([`Forum::refreshed`]).
//! - Tags set (the answer, or `conversation.forum_tags_updated`) replace
//!   the forum's; a tag gone comes off its posts.
//! - A post changed (the answer, or `conversation.forum_post_updated`)
//!   changes in place and moves if its pin did; one that no longer has the
//!   filter's tags goes.
//! - A post made (`conversation.thread_created`) shows where the order
//!   puts it, if that is among the posts loaded.
//! - The posts opened last ([`OPENED_MAX`]) are kept beside the pages: a
//!   post open in its thread keeps its title while another filter or sort
//!   doesn't show it. Pages and changes keep them current.
//! - A new post's title and tags stay when its panel closes unsent (its
//!   words are the forum's draft), for the last [`UNSENT_MAX`] forums.
//! - Signing out or in forgets it all; an archived forum is forgotten.

use std::collections::{BTreeMap, VecDeque};

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ConversationReply, ForumCursor, ForumPage, ForumPost,
    ForumPostUpdated, ForumQuery, ForumTag, ForumTags, NewPost, Push, Reply,
};

/// How many opened posts are kept beside the pages.
pub const OPENED_MAX: usize = 20;
/// How many forums keep the title and tags of a post not sent.
pub const UNSENT_MAX: usize = 20;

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
        apply(post, now);
        let filter = self.query.tags.clone();
        self.posts
            .retain(|p| filter.is_empty() || p.tags.iter().any(|t| filter.contains(t)));
        self.sort();
    }

    /// The first page came again as `page`: the posts under it stay when
    /// they still follow on from it, and those it should have had but
    /// hasn't go. They do when one of the page's posts is where it was: a
    /// post made or moved since is above it, so on the page. Where the next
    /// page then starts (as before); `None`: starting over.
    fn refreshed(&mut self, page: &ForumPage) -> Option<Option<ForumCursor>> {
        let sort = self.query.sort;
        let end = page.next.and(page.posts.last()).map(|p| p.cursor(sort));
        let follows = page.posts.iter().any(|now| {
            self.posts
                .iter()
                .any(|p| p.thread.id == now.thread.id && p.cursor(sort) == now.cursor(sort))
        });
        match end {
            Some(end) if self.loaded && follows => {
                self.posts.retain(|p| p.cursor(sort).order() < end.order());
                // Only the first page was in: the next starts after this one.
                if self.posts.is_empty() {
                    return None;
                }
                Some(self.next)
            }
            _ => {
                self.posts.clear();
                None
            }
        }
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

/// `post` as `now` says it is; true if it changed.
fn apply(post: &mut ForumPost, now: &ForumPostUpdated) -> bool {
    let same =
        post.title == now.title && post.tags == now.tags && post.pinned_at_ms == now.pinned_at_ms;
    post.title.clone_from(&now.title);
    post.tags.clone_from(&now.tags);
    post.pinned_at_ms = now.pinned_at_ms;
    !same
}

/// The forums store: by forum channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Forums {
    by_forum: BTreeMap<ChannelId, Forum>,
    /// The posts opened last, newest first (`None`: not in a page yet).
    opened: VecDeque<(ChannelId, Option<ForumPost>)>,
    /// New posts' titles and tags as last written, by forum, newest first.
    unsent: VecDeque<(ChannelId, NewPost)>,
}

impl Forums {
    /// `forum`'s posts as shown, in order.
    #[must_use]
    pub fn posts(&self, forum: ChannelId) -> &[ForumPost] {
        self.by_forum.get(&forum).map_or(&[], |f| &f.posts)
    }

    /// Post `post` (its thread's channel): in whichever forum shows it, or
    /// as it was opened.
    #[must_use]
    pub fn post(&self, post: ChannelId) -> Option<&ForumPost> {
        self.by_forum
            .values()
            .find_map(|f| f.posts.iter().find(|p| p.thread.id == post))
            .or_else(|| self.opened.iter().find(|(id, _)| *id == post)?.1.as_ref())
    }

    /// Thread `post` was opened: if it is a post (known now, or once a page
    /// has it) it is kept while it is among the last [`OPENED_MAX`],
    /// whatever its forum shows.
    pub fn opened(&mut self, post: ChannelId) {
        let known = self.post(post).cloned();
        self.opened.retain(|(id, _)| *id != post);
        self.opened.push_front((post, known));
        self.opened.truncate(OPENED_MAX);
    }

    /// The title and tags of the post being written in `forum`, kept when
    /// its panel closed.
    #[must_use]
    pub fn unsent(&self, forum: ChannelId) -> Option<&NewPost> {
        self.unsent
            .iter()
            .find(|(f, _)| *f == forum)
            .map(|(_, p)| p)
    }

    /// Keeps the title and tags of the post being written in `forum`
    /// (`None`, or nothing in them: forgets them), for the last
    /// [`UNSENT_MAX`] forums.
    pub fn keep_unsent(&mut self, forum: ChannelId, post: Option<NewPost>) {
        self.unsent.retain(|(f, _)| *f != forum);
        if let Some(post) = post.filter(|p| !p.title.is_empty() || !p.tags.is_empty()) {
            self.unsent.push_front((forum, post));
            self.unsent.truncate(UNSENT_MAX);
        }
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
        let of = |p: &Option<ForumPost>| p.as_ref().is_some_and(|p| p.thread.channel == forum);
        self.opened.retain(|(_, post)| !of(post));
        self.unsent.retain(|(f, _)| *f != forum);
        self.by_forum.remove(&forum).is_some()
    }

    /// Forgets everything (signed out, or someone else signed in); the
    /// forums that had anything.
    pub fn clear(&mut self) -> Vec<ChannelId> {
        self.opened.clear();
        self.unsent.clear();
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
                    let kept_next = if next { None } else { f.refreshed(page) };
                    for post in &page.posts {
                        f.posts.retain(|p| p.thread.id != post.thread.id);
                        f.posts.push(post.clone());
                        for (id, opened) in &mut self.opened {
                            if *id == post.thread.id {
                                *opened = Some(post.clone());
                            }
                        }
                    }
                    f.sort();
                    f.tags.clone_from(&page.tags);
                    f.next = kept_next.unwrap_or(page.next);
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
        let kept: Vec<_> = now.tags.iter().map(|t| t.id).collect();
        for post in self.opened.iter_mut().filter_map(|(_, p)| p.as_mut()) {
            if post.thread.channel == now.forum {
                post.tags.retain(|t| kept.contains(t));
            }
        }
        let f = self.by_forum.get_mut(&now.forum)?;
        let before = f.clone();
        f.tags_now(now);
        (*f != before).then_some(now.forum)
    }

    fn post_now(&mut self, now: &ForumPostUpdated) -> Option<ChannelId> {
        let mut changed = false;
        for (id, post) in &mut self.opened {
            if let Some(post) = post.as_mut().filter(|_| *id == now.post) {
                changed |= apply(post, now);
            }
        }
        if let Some(f) = self.by_forum.get_mut(&now.forum) {
            let before = f.clone();
            f.post_now(now);
            changed |= *f != before;
        }
        changed.then_some(now.forum)
    }
}

#[cfg(test)]
mod tests;
