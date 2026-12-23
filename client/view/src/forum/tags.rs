//! A forum's tags as its managers change them ("Manage tags", slice 9.5):
//! a draft of the whole list, in order, sent whole. A tag kept keeps its id
//! (its posts keep it, renamed); a tag removed comes off its posts.

use kizuna_client_core::backend::conversation::check_tags;
use kizuna_client_core::backend::conversation::limits::FORUM_TAGS_MAX;
use kizuna_client_core::backend::{ChannelId, TagDraft};
use kizuna_client_engine::Engine;

/// `forum`'s tags now, as a draft to change.
#[must_use]
pub fn draft(engine: &Engine, forum: ChannelId) -> Vec<TagDraft> {
    engine
        .forums()
        .tags(forum)
        .iter()
        .map(|t| TagDraft {
            id: Some(t.id),
            name: t.name.clone(),
            emoji: t.emoji.clone(),
        })
        .collect()
}

/// Room for one more tag.
#[must_use]
pub const fn room(tags: usize) -> bool {
    tags < FORUM_TAGS_MAX
}

/// The first tag that breaks a rule (its place), and why, in the server's
/// words.
#[must_use]
pub fn problem(tags: &[TagDraft]) -> Option<(usize, &'static str)> {
    (0..tags.len()).find_map(|i| check_tags(tags.get(..=i)?).err().map(|why| (i, why)))
}

/// What Save sends: the draft's names trimmed; `None` when it says what the
/// forum has already.
#[must_use]
pub fn change(engine: &Engine, forum: ChannelId, tags: &[TagDraft]) -> Option<Vec<TagDraft>> {
    let tags: Vec<TagDraft> = tags
        .iter()
        .map(|t| TagDraft {
            id: t.id,
            name: t.name.trim().to_owned(),
            emoji: t.emoji.clone(),
        })
        .collect();
    (tags != draft(engine, forum)).then_some(tags)
}
