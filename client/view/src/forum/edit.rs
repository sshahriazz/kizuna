//! Changing a post ("Edit post", slice 9.5): its title and tags, as its
//! dialog shows them, and pinning it. A change says only what is
//! different; nothing different sends nothing.

use kizuna_client_core::backend::conversation::limits::post_title;
use kizuna_client_core::backend::{ChannelId, ForumPostChange, ForumTagId};
use kizuna_client_engine::{Engine, Topic};

use super::{TagChip, choices, chosen_with};
use crate::ViewModel;

/// Which post, and the tags chosen for it (in the order chosen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPostArgs {
    pub forum: ChannelId,
    pub post: ChannelId,
    pub chosen: Vec<ForumTagId>,
}

/// The tags to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPostModel {
    /// The forum's tags, in its order: on if chosen; the rest disabled
    /// once a post's five are.
    pub tags: Vec<TagChip>,
}

impl ViewModel for EditPostModel {
    type Args = EditPostArgs;

    fn topics(_engine: &Engine, args: &EditPostArgs) -> Vec<Topic> {
        vec![Topic::Forum(args.forum)]
    }

    fn build(engine: &Engine, args: &EditPostArgs) -> Self {
        Self {
            tags: choices(engine, args.forum, &args.chosen),
        }
    }
}

impl EditPostArgs {
    /// `post` of `forum` as it is now, and its title; `None` when it isn't
    /// known here.
    #[must_use]
    pub fn of(engine: &Engine, forum: ChannelId, post: ChannelId) -> Option<(Self, String)> {
        let known = engine.forums().post(post)?;
        let args = Self {
            forum,
            post,
            chosen: known.tags.clone(),
        };
        Some((args, known.title.clone()))
    }

    /// The tags chosen with `tag` chosen too, or not any more; unchanged if
    /// it would be one too many.
    #[must_use]
    pub fn toggled(&self, tag: ForumTagId) -> Vec<ForumTagId> {
        chosen_with(&self.chosen, tag)
    }

    /// What Save sends: `title` (trimmed) and the tags, whichever is
    /// different from the post's; `None` if neither is.
    ///
    /// # Errors
    /// The title's rule broken, in the server's words: shown on the Title
    /// field.
    pub fn change(
        &self,
        engine: &Engine,
        title: &str,
    ) -> Result<Option<ForumPostChange>, &'static str> {
        let title = post_title(title)?;
        let forums = engine.forums();
        let known = forums.post(self.post);
        // The forum's order, only its tags.
        let tags: Vec<ForumTagId> = forums
            .tags(self.forum)
            .iter()
            .map(|t| t.id)
            .filter(|t| self.chosen.contains(t))
            .collect();
        let same_tags = known
            .is_some_and(|p| p.tags.len() == tags.len() && p.tags.iter().all(|t| tags.contains(t)));
        let mut change = ForumPostChange::of(self.post);
        change.title = known.is_none_or(|p| p.title != title).then_some(title);
        change.tags = (!same_tags).then_some(tags);
        Ok((change.title.is_some() || change.tags.is_some()).then_some(change))
    }
}

/// Pins `post`, or unpins it.
#[must_use]
pub fn pin(post: ChannelId, pinned: bool) -> ForumPostChange {
    ForumPostChange {
        pinned: Some(pinned),
        ..ForumPostChange::of(post)
    }
}
