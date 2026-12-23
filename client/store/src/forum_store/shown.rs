//! One forum as shown: its posts under a sort and a filter, and what each
//! page, push and answer does to them.

use std::collections::BTreeSet;

use kizuna_client_core::backend::{
    ChannelId, CommandId, ForumCursor, ForumPage, ForumPost, ForumPostUpdated, ForumQuery,
    ForumTag, ForumTagId, ForumTags,
};

/// The most pinned posts not loaded that are kept count of: one is enough
/// to ask for the first page again.
const MISSING_MAX: usize = 50;

/// One forum as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown {
    /// The sort and filter shown (its `after` and `limit` unused).
    pub query: ForumQuery,
    pub posts: Vec<ForumPost>,
    pub tags: Vec<ForumTag>,
    /// The server has said what its tags are (none is an answer too).
    pub tags_known: bool,
    /// They are the server's now: a page said so, and no change since can
    /// have been missed.
    pub tags_current: bool,
    /// Where the next page starts; `None`: no more.
    pub next: Option<ForumCursor>,
    pub loaded: bool,
    /// The fetch on its way, if any, and whether it asks for the next page.
    pub fetching: Option<(CommandId, bool)>,
    /// The last fetch failed (the posts are as they were before).
    pub error: Option<String>,
    /// The fetch that failed asked for the next page (else the first).
    pub failed_next: bool,
    /// The filter changed under it (a tag deleted): its first page is to be
    /// asked for.
    stale: bool,
    /// Posts pinned that aren't here and aren't known: the first page has
    /// them.
    missing: BTreeSet<ChannelId>,
}

impl Shown {
    /// A forum asked for as `query`, nothing known of it.
    pub fn new(query: ForumQuery) -> Self {
        Self {
            query,
            posts: Vec::new(),
            tags: Vec::new(),
            tags_known: false,
            tags_current: false,
            next: None,
            loaded: false,
            fetching: None,
            error: None,
            failed_next: false,
            stale: false,
            missing: BTreeSet::new(),
        }
    }

    /// Fetch `id` went, for the next page (`next`) or the first.
    pub fn asked(&mut self, id: CommandId, next: bool) {
        self.fetching = Some((id, next));
        if !next {
            self.stale = false;
            self.missing.clear();
        }
    }

    /// In the sort and filter `query`: nothing loaded.
    pub fn start_over(&mut self, query: ForumQuery) {
        self.query = query;
        self.posts.clear();
        self.next = None;
        self.loaded = false;
    }

    /// Its first page is to be asked for again: now, if its filter changed;
    /// else once nothing is on its way.
    pub fn wants_first(&self) -> bool {
        self.stale || (self.fetching.is_none() && !self.missing.is_empty())
    }

    /// Whether a post with `tags` shows under the filter.
    fn shows(&self, tags: &[ForumTagId]) -> bool {
        self.query.tags.is_empty() || tags.iter().any(|t| self.query.tags.contains(t))
    }

    /// In the order the server pages them.
    fn sort(&mut self) {
        let sort = self.query.sort;
        self.posts
            .sort_by_key(|p| std::cmp::Reverse(p.cursor(sort).order()));
    }

    /// A page came: the first (again, maybe), or the `next`.
    pub fn page(&mut self, page: &ForumPage, next: bool) {
        let kept_next = if next { None } else { self.refreshed(page) };
        for post in &page.posts {
            self.posts.retain(|p| p.thread.id != post.thread.id);
            self.posts.push(post.clone());
            self.missing.remove(&post.thread.id);
        }
        self.sort();
        self.next = kept_next.unwrap_or(page.next);
        self.loaded = true;
        self.error = None;
        self.set_tags(&page.tags);
        self.tags_current = true;
    }

    /// The forum's tags are `now`: one gone comes off its posts.
    pub fn tags_now(&mut self, now: &ForumTags) {
        let kept: Vec<_> = now.tags.iter().map(|t| t.id).collect();
        for post in &mut self.posts {
            post.tags.retain(|t| kept.contains(t));
        }
        self.set_tags(&now.tags);
    }

    /// The forum's tags are `tags`. One filtered by that is gone leaves the
    /// filter, which then shows other posts: they are asked for (what is on
    /// its way answers the old filter).
    fn set_tags(&mut self, tags: &[ForumTag]) {
        self.tags = tags.to_vec();
        self.tags_known = true;
        let mut query = self.query.clone();
        query.tags.retain(|t| tags.iter().any(|tag| tag.id == *t));
        if query != self.query {
            self.start_over(query);
            self.fetching = None;
            self.error = None;
            self.stale = true;
        }
    }

    /// A post changed: in place, or taking its new place. `known`: the post
    /// as it is now, when it isn't among those loaded but is known. One
    /// that isn't known and belongs on top is missing.
    pub fn post_now(&mut self, now: &ForumPostUpdated, known: Option<&ForumPost>) {
        if let Some(post) = self.posts.iter_mut().find(|p| p.thread.id == now.post) {
            apply(post, now);
            if !self.shows(&now.tags) {
                self.posts.retain(|p| p.thread.id != now.post);
            }
            self.sort();
        } else if let Some(post) = known {
            self.made(post);
        } else if now.pinned_at_ms.is_none() || !self.shows(&now.tags) {
            self.missing.remove(&now.post);
        } else if (self.loaded || self.fetching.is_some()) && self.missing.len() < MISSING_MAX {
            self.missing.insert(now.post);
        }
    }

    /// The first page came again as `page`: the posts under it stay when
    /// they still follow on from it, and those it should have had but
    /// hasn't go. They do when one of the page's posts is where it was: a
    /// post made or moved since is above it, so on the page. A pinned one
    /// doesn't tell: it is on top however many posts were made under it.
    /// Where the next page then starts (as before); `None`: starting over.
    fn refreshed(&mut self, page: &ForumPage) -> Option<Option<ForumCursor>> {
        let sort = self.query.sort;
        let end = page.next.and(page.posts.last()).map(|p| p.cursor(sort));
        let mut unpinned = page.posts.iter().filter(|p| p.pinned_at_ms.is_none());
        let follows = unpinned.any(|now| {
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

    /// A post made, or known from before: shown if the order puts it among
    /// those loaded.
    pub fn made(&mut self, post: &ForumPost) {
        if !self.loaded
            || !self.shows(&post.tags)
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
pub(super) fn apply(post: &mut ForumPost, now: &ForumPostUpdated) -> bool {
    let same =
        post.title == now.title && post.tags == now.tags && post.pinned_at_ms == now.pinned_at_ms;
    post.title.clone_from(&now.title);
    post.tags.clone_from(&now.tags);
    post.pinned_at_ms = now.pinned_at_ms;
    !same
}
