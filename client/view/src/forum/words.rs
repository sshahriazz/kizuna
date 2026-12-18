//! What a forum's grid and its new post say (rule 5 in the crate docs: one
//! place each): docs/04's ("👍 14 · 12 replies · 3 h ago", §9.8's forum
//! post card) and the approved sample's (`ui-v1`'s forum grid: "Posts",
//! "Filter by tag", "Sort", "Latest activity", "Newest", "Most replies",
//! "Most votes", "Pinned", "No posts with these tags", "Choose other tags,
//! or show every post.", "Show every post", and a card's name "How to post
//! an idea, pinned, by Elena Petrova, tags: …, 4 replies, 21 votes, active
//! 6d ago").
//!
//! Not in docs/04 or the sample yet (written here for the copy pass to
//! settle):
//!
//! - [`LOADING`] "Loading posts", [`LOAD_FAILED`] "Couldn't load the posts.
//!   Check your connection and try again.", [`LOADING_MORE`] "Loading more
//!   posts…" and [`MORE_FAILED`] "Couldn't load more posts." (after the
//!   threads inbox's).
//! - [`REFRESH_FAILED`] "Couldn't refresh the posts." (the first page asked
//!   again after reconnecting).
//! - [`EMPTY`] "No posts yet" and [`EMPTY_SENTENCE`] (a forum with none).
//! - A new post on its way: [`POSTING`] "Posting…", [`POST_QUEUED`], and
//!   refused [`POST_FAILED`] "Couldn't post." with Try again and
//!   [`DISCARD`] "Discard"; held, [`POST_HELD`]; rejected, [`POST_REJECTED`] (after the channel's
//!   "Sending…", "Will send when you're back online", "Couldn't send.").
//! - The new post: [`NEW_POST`] "New post" (its button, its panel's title
//!   and landmark), [`CLOSE_NEW_POST`] "Close new post", [`TITLE`] "Title",
//!   [`TAGS`] "Tags" and [`TAGS_HINT`] "Choose up to 5." The sample had no
//!   way to start a post.
//! - A card's name says "last active 3 minutes ago" (the sample's "active
//!   6d ago", with the spoken time the threads inbox uses).

use kizuna_client_core::backend::ForumSort;

use crate::channel::words::{count, replies};

/// The cards' list (the sample's).
pub const POSTS: &str = "Posts";
/// The tag filters' group (the sample's).
pub const FILTER: &str = "Filter by tag";
/// The sort's select (the sample's "Sort: Latest activity").
pub const SORT: &str = "Sort";
/// On a pinned post's card, after `pin` (the sample's).
pub const PINNED: &str = "Pinned";
/// The forum is loading its first page.
pub const LOADING: &str = "Loading posts";
/// The first page failed.
pub const LOAD_FAILED: &str = "Couldn't load the posts. Check your connection and try again.";
/// The next page is on its way (the grid's end).
pub const LOADING_MORE: &str = "Loading more posts…";
/// The next page failed (the grid's end, with Try again).
pub const MORE_FAILED: &str = "Couldn't load more posts.";
/// The first page, asked again after reconnecting, failed while the cards
/// show (the grid's end, with Try again).
pub const REFRESH_FAILED: &str = "Couldn't refresh the posts.";
/// A forum with no posts: the headline…
pub const EMPTY: &str = "No posts yet";
/// …and its sentence.
pub const EMPTY_SENTENCE: &str = "Start a post to share an idea or ask a question.";
/// No post has the tags chosen (the sample's): the headline…
pub const NONE_TAGGED: &str = "No posts with these tags";
/// …its sentence…
pub const NONE_TAGGED_SENTENCE: &str = "Choose other tags, or show every post.";
/// …and its button, which clears the tags (the sample's).
pub const SHOW_ALL: &str = "Show every post";
/// A card whose first message is gone (docs/04's reply quote words).
pub const FIRST_GONE: &str = crate::channel::words::ORIGINAL_DELETED;
/// A card whose first message's key is gone.
pub const FIRST_UNREADABLE: &str = crate::channel::words::UNREADABLE;

/// Starting a post: the forum's button, the panel's title and landmark.
pub const NEW_POST: &str = "New post";
/// The new post panel's close button.
pub const CLOSE_NEW_POST: &str = "Close new post";
/// The new post's title field.
pub const TITLE: &str = "Title";
/// The new post's tags (a group of toggles).
pub const TAGS: &str = "Tags";
/// Under the tags: how many a post takes.
pub const TAGS_HINT: &str = "Choose up to 5.";
/// A new post on its way (the composer's place while it goes).
pub const POSTING: &str = "Posting…";
/// A new post written offline.
pub const POST_QUEUED: &str = "Will post when you're back online";
/// A new post the server refused, before its words and Try again.
pub const POST_FAILED: &str = "Couldn't post.";
/// Drops a refused post (its title and tags stay for another go).
pub const DISCARD: &str = "Discard";
/// A new post a moderator didn't approve, before their reason (if any) and
/// Discard.
pub const POST_REJECTED: &str = "A moderator didn't approve this post.";
/// A new post held for a moderator's review.
pub const POST_HELD: &str = "Your post is waiting for a moderator's review.";

/// A rejected post's line: "A moderator didn't approve this post. Off
/// topic." (their words after ours, if any).
#[must_use]
pub fn post_rejected(why: &str) -> String {
    if why.is_empty() {
        POST_REJECTED.to_owned()
    } else {
        format!("{POST_REJECTED} {why}")
    }
}

/// A refused post's line: "Couldn't post. Title is required." (the server's
/// words after ours).
#[must_use]
pub fn post_failed(why: &str) -> String {
    if why.is_empty() {
        POST_FAILED.to_owned()
    } else {
        format!("{POST_FAILED} {why}")
    }
}

/// The sorts in the sample's order.
pub const SORTS: [ForumSort; 4] = [
    ForumSort::Activity,
    ForumSort::Newest,
    ForumSort::Replies,
    ForumSort::Votes,
];

/// A sort's name (the sample's).
#[must_use]
pub const fn sort_label(sort: ForumSort) -> &'static str {
    match sort {
        ForumSort::Activity => "Latest activity",
        ForumSort::Newest => "Newest",
        ForumSort::Replies => "Most replies",
        ForumSort::Votes => "Most votes",
    }
}

/// "14 votes" ("1 vote").
#[must_use]
pub fn votes(n: u32) -> String {
    count(usize::try_from(n).unwrap_or(usize::MAX), "vote", "votes")
}

/// A card's meta line (docs/04 §9.8): "👍 14 · 12 replies · 3 h ago".
#[must_use]
pub fn meta(vote: &str, votes: u32, reply_count: u32, ago: &str) -> String {
    let n = crate::channel::words::grouped(usize::try_from(votes).unwrap_or(usize::MAX));
    format!("{vote} {n} · {} · {ago}", replies(reply_count))
}

/// A card's name: "Search as you type, pinned, by Noah Williams, tags:
/// Performance, Design, 23 replies, 41 votes, last active 3 minutes ago".
#[must_use]
pub fn card_spoken(
    title: &str,
    pinned: bool,
    author: Option<&str>,
    tags: &[String],
    reply_count: u32,
    vote_count: u32,
    ago_spoken: &str,
) -> String {
    let mut out = title.to_owned();
    if pinned {
        out.push_str(", pinned");
    }
    if let Some(author) = author {
        out.push_str(", by ");
        out.push_str(author);
    }
    if !tags.is_empty() {
        out.push_str(", tags: ");
        out.push_str(&tags.join(", "));
    }
    out.push_str(&format!(
        ", {}, {}, last active {ago_spoken}",
        replies(reply_count),
        votes(vote_count)
    ));
    out
}
