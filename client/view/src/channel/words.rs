//! What the channel's rows say (rule 5 in the crate docs: one place each):
//! docs/04 §9.6's words and §12's voice, and the small formatters they
//! share. The calendar's words are with it: month and day names,
//! "Today" and "Yesterday" in `dates::DateWords`, "5 min ago" in
//! `dates::Calendar::ago`.
//!
//! Not in docs/04 yet (written here for the copy pass to settle):
//!
//! - [`LOADING_OLDER`] "Loading older messages…", [`OLDER_FAILED`]
//!   "Couldn't load older messages.", [`NEWER_FAILED`] "Couldn't load
//!   newer messages."
//! - [`start_of`] "This is the start of #general." and "This is the start
//!   of this conversation."
//! - An empty conversation's [`empty_start`] "This is the start of
//!   #general. Say hello!" (v1's, for every kind; a DM or a group by its
//!   title; G47).
//! - [`region`] "Messages in #general" (the list's name).
//! - [`UNREADABLE`] "This message can't be shown."
//! - [`HELD`] "Waiting for a moderator's review", [`REJECTED`] "A
//!   moderator didn't approve this message."
//! - [`ORIGINAL_MISSING`] "Original message unavailable".
//! - [`SPOILER`] "(spoiler)".
//! - [`UNKNOWN_ROLE`] "@unknown role", [`UNKNOWN_CHANNEL`] "#unknown",
//!   [`EVERYONE`] "@channel".
//! - The system lines: [`pinned`] "Ada pinned a message." ([`A_MESSAGE`]
//!   the link), [`joined`] "Ada joined #general." and "Ada joined."
//! - In a row's label: [`EDITED_SPOKEN`] "edited", [`PINNED_SPOKEN`]
//!   "pinned", [`MENTIONS_YOU`] "mentions you", [`FROM_A_THREAD`] "from a
//!   thread", [`link_preview`] "link preview: …", [`replying`] "Replying
//!   to Aiko: …" and "Replying: …", the states [`QUEUED_SPOKEN`] "will
//!   send when you're back online", [`HELD_SPOKEN`] "waiting for a
//!   moderator's review" and [`REJECTED_SPOKEN`] "not approved", and the
//!   thread's [`thread_spoken`] "3 replies, last reply 2 hours ago".
//! - The calendar's (`dates`): [`JUST_NOW`] "just now", "5 min ago" and
//!   "5 minutes ago", "3 days ago", "on 18 November", and the spoken
//!   "2 hours ago" (docs/04 has only "2 h ago").
//! - The typing line's (the store's `TypingLine::words`): "Mei Chen is
//!   typing…" and "Several people are typing…" (docs/04 has only "Aiko
//!   and Mateo are typing…").

use kizuna_client_core::backend::messaging::limits::REACTIONS_MAX;

/// The list's region ("Messages in #general"), for screen readers and F6.
pub const REGION: &str = "Messages";
/// The first page is on its way (the skeleton's group, §9.8).
pub const LOADING: &str = "Loading messages";
/// The first page failed (§12.2).
pub const LOAD_FAILED: &str = "Couldn't load this channel. Check your connection and try again.";
/// Loaded, and nothing in it (§12.2).
pub const EMPTY: &str = "No messages yet";
/// An older page is on its way (the top row).
pub const LOADING_OLDER: &str = "Loading older messages…";
/// The older page failed (the top row, with Try again).
pub const OLDER_FAILED: &str = "Couldn't load older messages.";
/// A newer page (or the newest again) failed while a list shows.
pub const NEWER_FAILED: &str = "Couldn't load newer messages.";
/// The "New messages" divider (§9.6).
pub const NEW_MESSAGES: &str = "New messages";
/// A tombstone (§9.6).
pub const DELETED: &str = "Message deleted";
/// A message whose key is gone (slice 6.2).
pub const UNREADABLE: &str = "This message can't be shown.";
/// After the time of a message edited (§9.6).
pub const EDITED: &str = "(edited)";
/// Yours, still on its way after `delay-pending` (§9.6; the kit times it).
pub const SENDING: &str = "Sending…";
/// Yours, written offline (§9.6).
pub const QUEUED: &str = "Will send when you're back online";
/// Yours, refused (§9.6), before the links "Try again" and "Delete".
pub const FAILED: &str = "Couldn't send.";
/// Yours, held for a moderator's review (10.4).
pub const HELD: &str = "Waiting for a moderator's review";
/// Yours, a moderator turned it down (10.4), before "Delete".
pub const REJECTED: &str = "A moderator didn't approve this message.";
/// A reply whose original was deleted (§9.6 "Reply quote").
pub const ORIGINAL_DELETED: &str = "Original message deleted";
/// A reply whose original isn't loaded here (nor brought with its page).
pub const ORIGINAL_MISSING: &str = "Original message unavailable";
/// The reactions bar, a toolbar (§11.3).
pub const REACTIONS: &str = "Reactions";
/// Why no new emoji can be added at [`REACTIONS_MAX`] (§8.8.5).
pub const REACTIONS_FULL: &str = "A message can have up to 20 different reactions.";
/// The jump pill far up with nothing new (§9.6).
pub const JUMP_TO_PRESENT: &str = "Jump to present";
/// The pill at the top when the first unread is above what is loaded.
pub const JUMP_TO_FIRST_UNREAD: &str = "Jump to first unread";
/// Jumping to a message (a search result, a reply's original) that couldn't be loaded
/// (S15; not in docs/04 yet: the next copy pass).
pub const JUMP_FAILED: &str = "Couldn't open that message.";

/// [`JUMP_FAILED`], and why in the server's words.
#[must_use]
pub fn jump_failed(why: &str) -> String {
    let why = why.trim();
    if why.is_empty() {
        JUMP_FAILED.to_owned()
    } else {
        format!("{JUMP_FAILED} {}.", why.trim_end_matches('.'))
    }
}
/// Jumping to the first unread message whose page couldn't be loaded (G48; not in docs/04 yet:
/// the next copy pass).
pub const FIRST_UNREAD_FAILED: &str = "Couldn't load the first unread message.";
/// A spoiler in a line read out or quoted: its words stay hidden.
pub const SPOILER: &str = "(spoiler)";
/// A time under a minute ago.
pub const JUST_NOW: &str = "just now";
/// A role mention whose role isn't known here.
pub const UNKNOWN_ROLE: &str = "@unknown role";
/// A channel link whose channel isn't known here.
pub const UNKNOWN_CHANNEL: &str = "#unknown";
/// @here, as its pill says.
pub const HERE: &str = "@here";
/// @channel (`<!channel>`, also called @everyone), as its pill says.
pub const EVERYONE: &str = "@channel";
/// In a pinned message's system line: the link to the message.
pub const A_MESSAGE: &str = "a message";

/// In a row's label: it was edited.
pub const EDITED_SPOKEN: &str = "edited";
/// In a row's label: it is pinned.
pub const PINNED_SPOKEN: &str = "pinned";
/// In a row's label: you saved it.
pub const SAVED_SPOKEN: &str = "saved";
/// In a row's label: it mentions you.
pub const MENTIONS_YOU: &str = "mentions you";
/// In a row's label: also sent to the channel from a thread.
pub const FROM_A_THREAD: &str = "from a thread";
/// Yours on its way, in its row's label (docs/04 §11's "sending").
pub const SENDING_SPOKEN: &str = "sending";
/// Yours written offline, in its row's label.
pub const QUEUED_SPOKEN: &str = "will send when you're back online";
/// Yours refused, in its row's label (docs/04 §11's "couldn't send").
pub const FAILED_SPOKEN: &str = "couldn't send";
/// Yours held for review, in its row's label.
pub const HELD_SPOKEN: &str = "waiting for a moderator's review";
/// Yours turned down by a moderator, in its row's label.
pub const REJECTED_SPOKEN: &str = "not approved";
/// Between the person and the link in a pinned message's system line.
const PINNED: &str = " pinned ";

/// The most characters of a body a row's label reads out.
pub const SPOKEN_MAX: usize = 500;
/// The most characters of the original a reply quote shows (the kit clamps
/// it to one line).
pub const EXCERPT_MAX: usize = 140;

/// The pill's words for `n` messages that came while far up: "1 new
/// message", "12 new messages".
#[must_use]
pub fn new_messages(n: usize) -> String {
    count(n, "new message", "new messages")
}

/// Said as a jump lands on the first unread message (G48): the divider's words, then the
/// message as its row is heard ("New messages: Mateo, 10:42, Morning").
#[must_use]
pub fn first_unread_spoken(label: &str) -> String {
    if label.is_empty() {
        NEW_MESSAGES.to_owned()
    } else {
        format!("{NEW_MESSAGES}: {label}")
    }
}

/// "1 reply", "1,204 replies".
#[must_use]
pub fn replies(n: u32) -> String {
    count(usize::try_from(n).unwrap_or(usize::MAX), "reply", "replies")
}

/// An empty conversation's sentence, as v1's: "This is the start of
/// #general. Say hello!", "This is the start of Aiko Tanaka. Say hello!"
/// (a title not known here: "of this conversation").
#[must_use]
pub fn empty_start(title: Option<&str>) -> String {
    let title = title.unwrap_or("this conversation");
    format!("This is the start of {title}. Say hello!")
}

/// "This is the start of #general." (a channel whose name isn't known
/// here: "of this conversation").
#[must_use]
pub fn start_of(channel: Option<&str>) -> String {
    match channel {
        Some(name) => format!("This is the start of #{name}."),
        None => "This is the start of this conversation.".to_owned(),
    }
}

/// "Messages in #general".
#[must_use]
pub fn region(channel: Option<&str>) -> String {
    match channel {
        Some(name) => format!("{REGION} in #{name}"),
        None => REGION.to_owned(),
    }
}

/// A link card in a row's label: "link preview: Kizuna 2.0 is out".
#[must_use]
pub fn link_preview(named: &str) -> String {
    format!("link preview: {}", one_line(named, EXCERPT_MAX))
}

/// A reply quote's label: "Replying to Aiko: the deploy is green" (no
/// author when the original is gone or not loaded).
#[must_use]
pub fn replying(author: Option<&str>, text: &str) -> String {
    match author {
        Some(name) => format!("Replying to {name}: {text}"),
        None => format!("Replying: {text}"),
    }
}

/// One emoji in the reactions summary: "🎉 1,204, you reacted".
#[must_use]
pub fn reaction_spoken(emoji: &str, count: u32, mine: bool) -> String {
    let n = grouped(usize::try_from(count).unwrap_or(usize::MAX));
    if mine {
        format!("{emoji} {n}, you reacted")
    } else {
        format!("{emoji} {n}")
    }
}

/// The reactions summary (docs/04 §11): "2 reactions: 🎉 12, you
/// reacted; ❤️ 4".
#[must_use]
pub fn reactions_summary(each: &[String]) -> String {
    format!(
        "{}: {}",
        count(each.len(), "reaction", "reactions"),
        each.join("; ")
    )
}

/// The thread line's time (§9.6): "Last reply 2 h ago".
#[must_use]
pub fn last_reply(short: &str) -> String {
    format!("Last reply {short}")
}

/// The thread line's label: "3 replies, last reply 2 hours ago".
#[must_use]
pub fn thread_spoken(count_label: &str, spoken: &str) -> String {
    format!("{count_label}, last reply {spoken}")
}

/// A pinned message's system line between the person and the link.
#[must_use]
pub fn pinned() -> (&'static str, &'static str, &'static str) {
    (PINNED, A_MESSAGE, ".")
}

/// A join's system line after the person: " joined #general." (" joined."
/// where the channel's name isn't known here).
#[must_use]
pub fn joined(channel: Option<&str>) -> String {
    match channel {
        Some(name) => format!(" joined #{name}."),
        None => " joined.".to_owned(),
    }
}

/// `n` and its noun, the number grouped: "1 reply", "3 replies",
/// "1,204 replies".
#[must_use]
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", grouped(n), if n == 1 { one } else { many })
}

/// `n` in groups of three ("1,204"), as screen readers hear counts in
/// full (the kit's `text::grouped`, for portable models).
#[must_use]
pub fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Whether `n` different emoji are as many as a message takes.
#[must_use]
pub fn reactions_full(n: usize) -> bool {
    n >= REACTIONS_MAX
}

/// `text` on one line (its white space runs made single spaces), at most
/// `max` characters, then "…".
#[must_use]
pub fn one_line(text: &str, max: usize) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    clip(out, max)
}

/// `text` cut to `max` characters, with "…" when it was longer.
#[must_use]
pub fn clip(text: String, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => {
            let mut cut = text;
            cut.truncate(at);
            cut.push('…');
            cut
        }
        None => text,
    }
}
