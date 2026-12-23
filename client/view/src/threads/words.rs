//! What the threads inbox and a thread's panel say (rule 5 in the crate
//! docs: one place each): docs/04's words ("Thread", the thread summary's
//! "3 replies") and the approved sample's (`ui-v1`: the inbox's "Threads
//! you're in", "All caught up", "Mark all read", "No threads yet" and
//! "Threads you start or reply to show here.", the card's "12 replies ·
//! last 3m ago", the panel's "#design · 12 replies", "Close thread" and
//! "Replies", and "No replies yet").
//!
//! Not in docs/04 yet (written here for the copy pass to settle):
//!
//! - [`LOADING`] "Loading threads" (the skeleton's group) and
//!   [`LOAD_FAILED`] "Couldn't load your threads. Check your connection
//!   and try again." (after the channel's).
//! - [`LOADING_MORE`] "Loading more threads…" and [`MORE_FAILED`]
//!   "Couldn't load more threads." (the list's end).
//! - [`unread_summary`]'s "1,204 with new replies" (the sample has only
//!   small numbers: "3 with new replies").
//! - [`also_send`] "Also send to #design" ("Also send to the channel"
//!   where its name isn't known; the option shown with it).
//! - [`FOLLOW`] "Follow thread" (the panel header's toggle, pressed while
//!   you follow it; G107, not in the sample).
//! - [`ROOT_FAILED`] "Couldn't load the message this thread started from."
//!   (in the root's place, with Try again; G13, not in the sample).

use crate::channel::words::{grouped, replies, thread_spoken};

/// The threads inbox's list (the sample's).
pub const LIST: &str = "Threads you're in";
/// No thread has new replies.
pub const ALL_CAUGHT_UP: &str = "All caught up";
/// The inbox's button that reads them all.
pub const MARK_ALL_READ: &str = "Mark all read";
/// The inbox, empty (§9.8's empty state): the headline…
pub const EMPTY: &str = "No threads yet";
/// …and its sentence.
pub const EMPTY_SENTENCE: &str = "Threads you start or reply to show here.";
/// The first page is on its way.
pub const LOADING: &str = "Loading threads";
/// The first page failed.
pub const LOAD_FAILED: &str = "Couldn't load your threads. Check your connection and try again.";
/// The next page is on its way (the list's end).
pub const LOADING_MORE: &str = "Loading more threads…";
/// The next page failed (the list's end, with Try again).
pub const MORE_FAILED: &str = "Couldn't load more threads.";
/// At the end of a card's label: it has new replies.
pub const UNREAD_SPOKEN: &str = "unread";
/// A card's root when it is gone (docs/04's reply quote words).
pub const ROOT_DELETED: &str = crate::channel::words::ORIGINAL_DELETED;
/// A card's root whose key is gone.
pub const ROOT_UNREADABLE: &str = crate::channel::words::UNREADABLE;

/// The panel's title (docs/04 §9.5: a pane's, in `heading`).
pub const THREAD: &str = "Thread";
/// A forum post's panel title until its own title is known.
pub const POST: &str = "Post";
/// The panel's close button (the sample's).
pub const CLOSE: &str = "Close thread";
/// The replies' list (the sample's group).
pub const REPLIES: &str = "Replies";
/// A thread with no replies (the sample's, its inbox's words).
pub const NO_REPLIES: &str = "No replies yet";
/// The root, fetched on its own, failed (in its place, with Try again).
pub const ROOT_FAILED: &str = "Couldn't load the message this thread started from.";
/// The panel header's toggle: pressed while you follow the thread (its
/// replies count as unread and it is in your threads inbox).
pub const FOLLOW: &str = "Follow thread";

/// "3 with new replies" (or [`ALL_CAUGHT_UP`] for none).
#[must_use]
pub fn unread_summary(n: u32) -> String {
    if n == 0 {
        ALL_CAUGHT_UP.to_owned()
    } else {
        let n = grouped(usize::try_from(n).unwrap_or(usize::MAX));
        format!("{n} with new replies")
    }
}

/// A card's summary and its spoken form: "12 replies · last 2 h ago" and
/// "12 replies, last reply 2 hours ago" (no time when no reply is known).
#[must_use]
pub fn summary(reply_count: u32, last: Option<(String, String)>) -> (String, String) {
    let count_label = replies(reply_count);
    match last {
        Some((short, spoken)) => (
            format!("{count_label} · last {short}"),
            thread_spoken(&count_label, &spoken),
        ),
        None => (count_label.clone(), count_label),
    }
}

/// The panel's subtitle: "#design · 12 replies" ("12 replies" where the
/// channel's name isn't known here; only "#design" while the count isn't).
#[must_use]
pub fn place_line(place: Option<&str>, reply_count: Option<u32>) -> String {
    let n = reply_count.map(replies);
    match (place, n) {
        (Some(place), Some(n)) => format!("{place} · {n}"),
        (Some(place), None) => place.to_owned(),
        (None, Some(n)) => n,
        (None, None) => String::new(),
    }
}

/// The composer's option to send a reply to the channel too: "Also send to
/// #design" ("Also send to the channel" where its name isn't known).
#[must_use]
pub fn also_send(place: Option<&str>) -> String {
    format!("Also send to {}", place.unwrap_or("the channel"))
}
