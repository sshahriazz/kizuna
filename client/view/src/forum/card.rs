//! A forum post as its card shows it (docs/04 §9.8 "A forum post card";
//! the sample's grid): its title, its first words clamped to two lines,
//! its tags, who started it, and "👍 14 · 12 replies · 3 h ago"; `pin`
//! when pinned.

use std::sync::Arc;

use kizuna_client_core::backend::conversation::limits::VOTE_EMOJI;
use kizuna_client_core::backend::{ForumPost, ForumTag};
use kizuna_client_engine::Engine;

use super::{ForumArgs, PostRights, words};
use crate::Window;
use crate::body::Body;
use crate::channel::{ChannelArgs, Face, excerpt};
use crate::threads::ThreadRef;

/// One of a post's tags, as its card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardTag {
    /// Empty: none (drawn as text first, docs/04 §9.7).
    pub emoji: String,
    pub name: String,
}

/// A post, as its card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostCard {
    /// What opening it shows: the post's thread (no root message: the
    /// first message is the thread's own).
    pub open: ThreadRef,
    pub title: String,
    /// Its first message's words on a line (the view clamps it to two), or
    /// that it is gone.
    pub excerpt: String,
    /// Its tags, in the forum's order.
    pub tags: Vec<CardTag>,
    pub pinned: bool,
    /// Who started it (`None`: not known).
    pub author: Option<Face>,
    /// "👍 14 · 12 replies · 3 h ago".
    pub meta: String,
    /// What you may do with it (its menu).
    pub rights: PostRights,
    /// What the keyboard keeps its place by: the post's id (two posts may
    /// share a title). Type-ahead matches the title.
    pub key: String,
    /// Its name, read out whole ([`words::card_spoken`]).
    pub a11y_label: String,
}

/// `post`'s card in `args`'s forum, whose tags are `tags` and which you
/// manage or not (`manages`).
pub(super) fn card(
    engine: &Engine,
    args: &ForumArgs,
    (tags, manages): (&[ForumTag], bool),
    post: &ForumPost,
) -> PostCard {
    let open = ThreadRef {
        thread: post.thread.id,
        channel: args.forum,
        root: None,
        workspace: args.workspace,
    };
    let excerpt = match &post.first {
        Some(first) if first.unreadable => words::FIRST_UNREADABLE.to_owned(),
        Some(first) => {
            let read_in = ChannelArgs {
                channel: args.forum,
                workspace: args.workspace,
                window: Window::default(),
                now: args.now,
                calendar: Arc::clone(&args.calendar),
            };
            excerpt(engine, &read_in, &Body::plain(first.text.clone()))
        }
        None => words::FIRST_GONE.to_owned(),
    };
    // The forum's order, not the post's.
    let tags: Vec<CardTag> = tags
        .iter()
        .filter(|t| post.tags.contains(&t.id))
        .map(|t| CardTag {
            emoji: t.emoji.clone(),
            name: t.name.clone(),
        })
        .collect();
    let started_by = post
        .thread
        .created_by
        .or_else(|| post.first.as_ref().map(|f| f.author));
    let author = started_by.map(|id| Face::of(engine.people(), None, id));
    let now_ms = args.now.unix_ms();
    let (ago, ago_spoken) = args.calendar.ago(post.last_activity_ms, now_ms);
    let pinned = post.pinned_at_ms.is_some();
    let spoken_tags: Vec<String> = tags
        .iter()
        .map(|t| {
            if t.emoji.is_empty() {
                t.name.clone()
            } else {
                format!("{} {}", t.emoji, t.name)
            }
        })
        .collect();
    let a11y_label = words::card_spoken(
        &post.title,
        pinned,
        author.as_ref().map(|f| f.name.as_str()),
        &spoken_tags,
        post.reply_count,
        post.votes,
        &ago_spoken,
    );
    PostCard {
        open,
        title: post.title.clone(),
        excerpt,
        tags,
        pinned,
        author,
        meta: words::meta(VOTE_EMOJI, post.votes, post.reply_count, &ago),
        rights: PostRights::on(engine, manages, post),
        key: post.thread.id.to_string(),
        a11y_label,
    }
}
