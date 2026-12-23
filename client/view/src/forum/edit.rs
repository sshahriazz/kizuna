//! Changing a post ("Edit post", slice 9.5): its title and tags, as its
//! dialog shows them, and pinning it. A change says only what this person
//! changed since the dialog opened, so what someone else changed meanwhile
//! stays; nothing changed sends nothing.

use kizuna_client_core::backend::conversation::limits::{
    POST_TAGS_MAX, TOO_MANY_POST_TAGS, post_title,
};
use kizuna_client_core::backend::{ChannelId, ForumPostChange, ForumTagId};
use kizuna_client_engine::{Engine, Topic};

use super::{TagChip, choices, chosen_with};
use crate::ViewModel;

/// Which post, as it was when its dialog opened, and the tags chosen for it
/// (in the order chosen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPostArgs {
    pub forum: ChannelId,
    pub post: ChannelId,
    /// Its title as the dialog opened.
    pub title: String,
    /// Its tags as the dialog opened.
    pub tags: Vec<ForumTagId>,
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
    /// `post` of `forum` as it is now; `None` when it isn't known here.
    #[must_use]
    pub fn of(engine: &Engine, forum: ChannelId, post: ChannelId) -> Option<Self> {
        let known = engine.forums().post(post)?;
        Some(Self {
            forum,
            post,
            title: known.title.clone(),
            tags: known.tags.clone(),
            chosen: known.tags.clone(),
        })
    }

    /// The tags chosen with `tag` chosen too, or not any more; unchanged if
    /// it would be one too many.
    #[must_use]
    pub fn toggled(&self, engine: &Engine, tag: ForumTagId) -> Vec<ForumTagId> {
        chosen_with(engine, self.forum, &self.chosen, tag)
    }

    /// What Save sends: `title` (trimmed) if this person changed it, and the
    /// tags if they chose or dropped any (the server takes them whole: the
    /// post's as they are now, with those changes); `None` if neither.
    ///
    /// # Errors
    /// The title's rule broken, or too many tags with someone else's, in
    /// the server's words: shown on the Title field.
    pub fn change(
        &self,
        engine: &Engine,
        title: &str,
    ) -> Result<Option<ForumPostChange>, &'static str> {
        let title = post_title(title)?;
        let mut change = ForumPostChange::of(self.post);
        change.title = (title != self.title).then_some(title);
        change.tags = self.changed_tags(engine);
        if change
            .tags
            .as_ref()
            .is_some_and(|t| t.len() > POST_TAGS_MAX)
        {
            return Err(TOO_MANY_POST_TAGS);
        }
        Ok((change.title.is_some() || change.tags.is_some()).then_some(change))
    }

    /// The post's tags now with those this person chose and without those
    /// they dropped, in the forum's order; `None` if that changes nothing.
    fn changed_tags(&self, engine: &Engine) -> Option<Vec<ForumTagId>> {
        let forums = engine.forums();
        let now = forums.post(self.post).map_or(&self.tags, |p| &p.tags);
        let kept = |t: &ForumTagId| match (self.tags.contains(t), self.chosen.contains(t)) {
            (false, true) => true,
            (true, false) => false,
            _ => now.contains(t),
        };
        let all = || forums.tags(self.forum).iter().map(|t| t.id);
        let tags: Vec<ForumTagId> = all().filter(kept).collect();
        (!all().filter(|t| now.contains(t)).eq(tags.iter().copied())).then_some(tags)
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
