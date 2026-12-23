//! A forum's tags as its managers change them ("Manage tags", slice 9.5):
//! a draft of the whole list, in order, sent whole. A tag kept keeps its id
//! (its posts keep it, renamed); a tag removed comes off its posts.
//!
//! The server takes the list whole, so what is sent is this person's
//! changes made to the forum's list as it is now ([`change`]): a tag
//! someone else added since the dialog opened stays, one they deleted
//! stays gone, and only a tag this person removed goes.

use kizuna_client_core::backend::conversation::check_tags;
use kizuna_client_core::backend::conversation::limits::FORUM_TAGS_MAX;
use kizuna_client_core::backend::{
    BackendError, ChannelId, ForumQuery, ForumTagId, Refusal, TagDraft,
};
use kizuna_client_engine::Engine;

use super::words;

/// `forum`'s tags now, as a draft to change; `None` while the server hasn't
/// said what they are (there is nothing to change yet: a list sent then
/// would delete them all).
#[must_use]
pub fn draft(engine: &Engine, forum: ChannelId) -> Option<Vec<TagDraft>> {
    let forums = engine.forums();
    forums.tags_known(forum).then(|| {
        forums
            .tags(forum)
            .iter()
            .map(|t| TagDraft {
                id: Some(t.id),
                name: t.name.clone(),
                emoji: t.emoji.clone(),
            })
            .collect()
    })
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

/// Someone else changed `forum`'s tags since they were `opened`.
#[must_use]
pub fn others_changed(engine: &Engine, forum: ChannelId, opened: &[TagDraft]) -> bool {
    draft(engine, forum).is_some_and(|now| now != opened)
}

/// What Save sends for `mine`, the list as it was `opened` and then changed
/// (its names trimmed): these changes made to the forum's list as it is
/// now. `None` when this person changed nothing, or the list already says
/// so.
///
/// # Errors
/// What the list is now isn't known for sure (offline, or just back:
/// [`Engine::can_set_forum_tags`]): why nothing can go yet. A list made
/// from the old one would delete what someone added meanwhile.
///
/// - A tag they removed goes; one someone else added stays, at the end if
///   they moved any, else where it is; one someone else deleted stays gone.
/// - A name or an emoji they changed is theirs, else as it is now.
/// - A new one named as one added meanwhile is that one.
pub fn change(
    engine: &Engine,
    forum: ChannelId,
    opened: &[TagDraft],
    mine: &[TagDraft],
) -> Result<Option<Vec<TagDraft>>, Refusal> {
    let mine: Vec<TagDraft> = mine
        .iter()
        .map(|t| TagDraft {
            name: t.name.trim().to_owned(),
            ..t.clone()
        })
        .collect();
    if mine == opened {
        return Ok(None);
    }
    engine.can_set_forum_tags(forum)?;
    let now = draft(engine, forum).unwrap_or_default();
    let merged = merged(opened, &mine, &now);
    Ok((merged != now).then_some(merged))
}

/// What the dialog says when Save's answer was `error`: the server's words,
/// or that the connection dropped.
#[must_use]
pub fn failed(error: &BackendError) -> &str {
    match error {
        BackendError::Refused(Refusal::NotConnected) => words::TAGS_DROPPED,
        _ => error.message(),
    }
}

/// The page to ask for when [`change`] can't tell what `forum`'s tags are
/// now: the first, unless one is on its way (after a reconnect one is; it
/// may have failed).
#[must_use]
pub fn to_ask(engine: &Engine, forum: ChannelId) -> Option<ForumQuery> {
    let forums = engine.forums();
    let asked = forums.tags_current(forum) || forums.fetching(forum);
    let ask = engine.status().is_connected() && !asked;
    ask.then(|| forums.first_page(forum)).flatten()
}

fn find(tags: &[TagDraft], id: ForumTagId) -> Option<&TagDraft> {
    tags.iter().find(|t| t.id == Some(id))
}

/// The changes from `opened` to `mine`, made to `now`.
fn merged(opened: &[TagDraft], mine: &[TagDraft], now: &[TagDraft]) -> Vec<TagDraft> {
    let unseen = |t: &&TagDraft| t.id.is_some_and(|id| find(opened, id).is_none());
    // `theirs` with what this person changed of it.
    let changed = |theirs: &TagDraft, mine: &TagDraft| {
        let was = theirs.id.and_then(|id| find(opened, id));
        let pick = |of: fn(&TagDraft) -> &String| {
            let kept = was.is_some_and(|was| of(was) == of(mine));
            of(if kept { theirs } else { mine }).clone()
        };
        TagDraft {
            id: theirs.id,
            name: pick(|t| &t.name),
            emoji: pick(|t| &t.emoji),
        }
    };
    let new = mine.iter().filter(|t| t.id.is_none()).filter(|t| {
        let name = t.name.to_lowercase();
        let mut added = now.iter().filter(unseen);
        !added.any(|a| a.name.to_lowercase() == name)
    });
    if moved(opened, mine) {
        // This person's order, then what they never saw.
        let known = mine.iter().filter_map(|t| match t.id {
            Some(id) => find(now, id).map(|theirs| changed(theirs, t)),
            None => new.clone().find(|n| *n == t).cloned(),
        });
        known.chain(now.iter().filter(unseen).cloned()).collect()
    } else {
        // The order now, then the new ones.
        let kept = now.iter().filter_map(|theirs| {
            let id = theirs.id?;
            match (find(mine, id), find(opened, id)) {
                (Some(mine), _) => Some(changed(theirs, mine)),
                (None, None) => Some(theirs.clone()),
                (None, Some(_)) => None,
            }
        });
        kept.chain(new.cloned()).collect()
    }
}

/// Whether `mine` orders `opened`'s tags otherwise, or has a new one before
/// one of them.
fn moved(opened: &[TagDraft], mine: &[TagDraft]) -> bool {
    let kept = mine.iter().take_while(|t| t.id.is_some()).count();
    let mut left = opened
        .iter()
        .filter(|t| t.id.is_some_and(|id| find(mine, id).is_some()))
        .map(|t| t.id);
    let in_order = mine.iter().take(kept).all(|t| left.next() == Some(t.id));
    !in_order || left.next().is_some()
}
