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
//! - A refused post's [`EDIT_AGAIN`] "Edit" with why it can't
//!   ([`CANT_EDIT`], [`FORM_IN_USE`]), and [`WAITING`] "Not posted yet"
//!   over your posts still on their way.
//! - Changing a post: [`EDIT_POST`], [`PIN`], [`UNPIN`]; the forum's tags:
//!   [`MANAGE_TAGS`] and its dialog's words ([`TAGS_CHANGED`] "Someone
//!   else changed the tags. Save keeps their changes too.",
//!   [`TAGS_DROPPED`] when the connection dropped as they were saved; what
//!   it says offline and just back is the engine's, [`TAGS_OFFLINE`] and
//!   [`TAGS_UNSURE`]); the grid's end past what it loads, [`FULL`].
//! - The new post: [`NEW_POST`] "New post" (its button, its panel's title
//!   and landmark), [`CLOSE_NEW_POST`] "Close new post", [`TITLE`] "Title",
//!   [`TAGS`] "Tags" and [`TAGS_HINT`] "Choose up to 5." The sample had no
//!   way to start a post.
//! - A card's name says "last active 3 minutes ago" (the sample's "active
//!   6d ago", with the spoken time the threads inbox uses).

use kizuna_client_core::backend::ForumSort;
pub use kizuna_client_engine::{TAGS_OFFLINE, TAGS_UNSURE};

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
/// The grid's end when the forum has more posts than it loads.
pub const FULL: &str =
    "These are the first 1,000 posts. Choose tags or another sort to find the others.";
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
/// Takes a refused post back to the form: its title, tags and words.
pub const EDIT_AGAIN: &str = "Edit";
/// Why a refused post can't go back to the form.
pub const CANT_EDIT: &str = "Its files or group mentions would be lost. Discard it to start over.";
/// Edit pressed while another post is being written.
pub const FORM_IN_USE: &str = "Send or clear the post you're writing first.";
/// Your posts still on their way, over the form.
pub const WAITING: &str = "Not posted yet";

/// A post's menu, named with its title ("Post actions: Dark mode").
pub const POST_ACTIONS: &str = "Post actions";
/// Opens a post (its menu).
pub const OPEN_POST: &str = "Open post";
/// Changes a post's title and tags (its menu; a dialog follows).
pub const EDIT_POST_ITEM: &str = "Edit post…";
/// The dialog's title.
pub const EDIT_POST: &str = "Edit post";
/// Pins a post to the top of the forum.
pub const PIN: &str = "Pin post";
/// Unpins it.
pub const UNPIN: &str = "Unpin post";
/// Heard as a post is pinned.
pub const POST_PINNED: &str = "Post pinned";
/// Heard as a post is unpinned.
pub const POST_UNPINNED: &str = "Post unpinned";
/// The dialogs' Save and Cancel.
pub const SAVE: &str = "Save";
/// See [`SAVE`].
pub const CANCEL: &str = "Cancel";

/// The bar's button for who manages the forum, and its dialog's title.
pub const MANAGE_TAGS: &str = "Manage tags";
/// Under the tags in their dialog.
pub const TAGS_NOTE: &str = "Removing a tag takes it off its posts.";
/// In the dialog once someone else changed the tags while it is open.
pub const TAGS_CHANGED: &str = "Someone else changed the tags. Save keeps their changes too.";
/// In the dialog when the connection dropped before Save was answered: it may have been done.
pub const TAGS_DROPPED: &str =
    "The connection dropped, so the tags may not be saved. Your changes stay here: save again.";
/// Adds a tag to the list.
pub const ADD_TAG: &str = "Add tag";
/// No tags in the dialog.
pub const NO_TAGS: &str = "No tags yet";
/// Every tag a forum takes is there.
pub const TAGS_FULL: &str = "A forum has at most 20 tags.";
/// A tag's menu: up the list…
pub const MOVE_UP: &str = "Move up";
/// …down…
pub const MOVE_DOWN: &str = "Move down";
/// …without its emoji…
pub const NO_EMOJI: &str = "Remove emoji";
/// …and off the list.
pub const REMOVE_TAG: &str = "Remove tag";

/// A tag's name field, by its place: "Tag 3 name".
#[must_use]
pub fn tag_name(place: usize) -> String {
    format!("Tag {} name", place + 1)
}

/// A tag's emoji button: "Emoji for Bug: 🐛", "Emoji for tag 3: none".
#[must_use]
pub fn tag_emoji(name: &str, place: usize, emoji: &str) -> String {
    let emoji = if emoji.is_empty() { "none" } else { emoji };
    format!("Emoji for {}: {emoji}", tag_named(name, place))
}

/// A tag's menu button: "Actions for Bug".
#[must_use]
pub fn tag_actions(name: &str, place: usize) -> String {
    format!("Actions for {}", tag_named(name, place))
}

/// Tag `name`, or by its place while it has no name ("tag 3").
#[must_use]
pub fn tag_named(name: &str, place: usize) -> String {
    let name = name.trim();
    if name.is_empty() {
        format!("tag {}", place + 1)
    } else {
        name.to_owned()
    }
}

/// Heard as a tag moves: "Bug, 2 of 6".
#[must_use]
pub fn tag_moved(name: &str, place: usize, of: usize) -> String {
    format!("{}, {} of {of}", tag_named(name, place), place + 1)
}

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
