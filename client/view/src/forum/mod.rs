//! Forum channels (docs/04 §9.8 "A forum post card", §9.7 "Forum tag",
//! "Chips"; work-list S16; catalog slice 9.5): a forum's grid and starting
//! a post, as plain data.
//!
//! - **The grid** ([`ForumModel`]): the forum's posts as cards
//!   ([`PostCard`]), pinned first, then in the sort chosen (the sample's
//!   four: latest activity, newest, most replies, most votes), maybe
//!   filtered to posts with any of some tags; over them the forum's tags as
//!   filter chips ([`TagChip`]) and the sort. Loading, failed and empty
//!   states as docs/04 §9.8 has them; "No posts with these tags" while a
//!   filter hides every post. The posts are the forums store's, which pages
//!   them in the server's order.
//! - **A post opens** as its thread ([`crate::threads::ThreadRef`] with no
//!   root: its first message is the thread's own), in the threads panel.
//! - **A new post** ([`NewPostModel`]): the forum's tags to choose from (at
//!   most [`POST_TAGS_MAX`]) and where it goes; the post's first message is
//!   the composer's (S5), sent with its title and tags; then where the post
//!   is on its way ([`PostState`]: posted, or refused with Try again).
//!   Your posts still on their way from before ([`WaitingPost`]) show
//!   there too, so a refused one is never out of reach.
//! - **Changing a post** ([`EditPostModel`], [`pin`]) and **the forum's
//!   tags** ([`tags`]), by who may ([`PostRights`], [`manages`]). What goes
//!   is what this person changed, so what someone else did meanwhile stays.
//! - **What is on screen stays** as the cards change: [`anchor`].
//! - **Words**: `words`, one place each.

mod anchor;
mod card;
mod edit;
mod new_post;
mod rights;
pub mod tags;
mod waiting;
pub mod words;

#[cfg(test)]
mod tests;

use std::sync::Arc;

/// What a new post's first message is sent with (the composer's).
pub use kizuna_client_core::backend::NewPost;
pub use kizuna_client_core::backend::conversation::limits::{FORUM_TAGS_MAX, POST_TAGS_MAX};
pub use kizuna_client_core::backend::{
    ChannelId, ForumPostChange, ForumQuery, ForumSort, ForumTagId, TagDraft, WorkspaceId,
};
use kizuna_client_engine::{Engine, Topic};

pub use anchor::anchor;
pub use card::{CardTag, PostCard};
pub use edit::{EditPostArgs, EditPostModel, pin};
/// A message of yours until the server has it: a new post once sent.
pub use kizuna_client_store::LocalId;
pub use new_post::{NewPostArgs, NewPostModel, PostState};
use new_post::{choices, chosen_with};
pub use rights::{PostRights, manages};
pub use waiting::{Known, WAITING_MAX, WaitingPost};

use crate::channel::{Calendar, Minute};
use crate::{Rows, ViewModel, Window};

/// The most posts the grid loads, page by page: past them it says how to
/// find the rest ([`words::FULL`]).
pub const POSTS_MAX: usize = 1000;

/// Which forum, which cards are in view, and the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumArgs {
    pub forum: ChannelId,
    pub workspace: Option<WorkspaceId>,
    pub window: Window,
    /// The wall clock's minute, the host's: "3 h ago".
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// Where the grid is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ForumState {
    /// Not asked for yet, or the first page (of this sort and filter) is on
    /// its way: the skeleton. The view asks as it shows.
    Loading,
    /// The first page failed: the screen error with Try again.
    Failed,
    /// Loaded: the cards (none: an empty state).
    Ready,
}

/// One of the forum's tags as a filter chip, or as a choice for a new post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagChip {
    pub id: ForumTagId,
    /// Empty: none (drawn as text first, docs/04 §9.7).
    pub emoji: String,
    pub name: String,
    /// Chosen (filtering by it, or on the new post).
    pub on: bool,
    /// It can't be chosen now (a new post has its five already).
    pub disabled: bool,
}

/// A forum's grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForumModel {
    pub state: ForumState,
    /// Why the first page (or the next) failed, the server's words.
    pub error: Option<String>,
    /// The sort and filter shown (the next ask starts from it).
    pub query: ForumQuery,
    /// The sort shown, as an index into [`words::SORTS`].
    pub sort: usize,
    /// The forum's tags, in its order, each on while the grid filters by it.
    pub tags: Vec<TagChip>,
    /// A tag filter is on ("No posts with these tags" when nothing shows).
    pub filtered: bool,
    /// The cards in the window (`total`: every loaded one).
    pub cards: Rows<PostCard>,
    /// You manage the forum and its tags are known: they are yours to set
    /// (Manage tags).
    pub set_tags: bool,
    /// More past the last loaded one (the view asks as the end nears); none
    /// once [`POSTS_MAX`] are loaded.
    pub more: bool,
    /// More than the grid loads: its end says how to find the rest.
    pub full: bool,
    /// The next page is on its way while cards show ("Loading more
    /// posts…"; not the first page asked again, as after reconnecting).
    pub loading_more: bool,
    /// `error` is the next page's: its Try again asks for that page.
    pub more_failed: bool,
    /// `error` is the first page's, asked again while cards show (after
    /// reconnecting): its Try again asks for the first page.
    pub refresh_failed: bool,
}

impl ViewModel for ForumModel {
    type Args = ForumArgs;

    fn topics(_engine: &Engine, args: &ForumArgs) -> Vec<Topic> {
        // The forum's posts and tags; people: the cards' authors and the
        // names mentions show; the workspace's channels and access: the
        // names in an excerpt's mentions.
        let mut topics = vec![Topic::Forum(args.forum), Topic::People];
        if let Some(ws) = args.workspace {
            topics.extend([Topic::Channels(ws), Topic::Access(ws)]);
        }
        topics
    }

    fn build(engine: &Engine, args: &ForumArgs) -> Self {
        let forums = engine.forums();
        let forum = args.forum;
        let error = forums.error(forum).map(str::to_owned);
        let state = match (forums.loaded(forum), &error) {
            (true, _) => ForumState::Ready,
            (false, Some(_)) if !forums.fetching(forum) => ForumState::Failed,
            (false, _) => ForumState::Loading,
        };
        let query = forums
            .first_page(forum)
            .unwrap_or_else(|| ForumQuery::first(forum));
        let tags: Vec<TagChip> = forums
            .tags(forum)
            .iter()
            .map(|t| TagChip {
                id: t.id,
                emoji: t.emoji.clone(),
                name: t.name.clone(),
                on: query.tags.contains(&t.id),
                disabled: false,
            })
            .collect();
        let ready = state == ForumState::Ready;
        let posts = if ready { forums.posts(forum) } else { &[] };
        let all_tags = forums.tags(forum);
        let manages = manages(engine, args.workspace, forum);
        let cards = Rows::collect(args.window, posts.len(), posts.iter(), |_, post| {
            card::card(engine, args, (all_tags, manages), post)
        });
        let next = ready && forums.next_page(forum).is_some();
        Self {
            state,
            error: error.clone(),
            sort: sort_index(query.sort),
            filtered: !query.tags.is_empty(),
            query,
            tags,
            cards,
            set_tags: manages && forums.tags_known(forum),
            more: next && posts.len() < POSTS_MAX,
            full: next && posts.len() >= POSTS_MAX,
            loading_more: ready && forums.fetching_next(forum),
            more_failed: ready && forums.failed_next(forum),
            refresh_failed: ready && error.is_some() && !forums.failed_next(forum),
        }
    }
}

/// `sort`'s place in [`words::SORTS`].
#[must_use]
pub fn sort_index(sort: ForumSort) -> usize {
    words::SORTS.iter().position(|s| *s == sort).unwrap_or(0)
}

impl ForumModel {
    /// The first page asked again in `sort`, with the same filter.
    #[must_use]
    pub fn sorted(&self, sort: ForumSort) -> ForumQuery {
        ForumQuery {
            sort,
            after: None,
            limit: 0,
            ..self.query.clone()
        }
    }

    /// The first page asked again with `tag` filtered by, or not any more.
    #[must_use]
    pub fn toggled(&self, tag: ForumTagId) -> ForumQuery {
        let mut tags = self.query.tags.clone();
        if let Some(at) = tags.iter().position(|t| *t == tag) {
            tags.remove(at);
        } else {
            tags.push(tag);
        }
        ForumQuery {
            tags,
            after: None,
            limit: 0,
            ..self.query.clone()
        }
    }

    /// The first page asked again with every post (no tags).
    #[must_use]
    pub fn unfiltered(&self) -> ForumQuery {
        ForumQuery {
            tags: Vec::new(),
            after: None,
            limit: 0,
            ..self.query.clone()
        }
    }
}
