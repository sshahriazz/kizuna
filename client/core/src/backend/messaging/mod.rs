//! Messaging beyond sending and history (C22): what a send may carry
//! (a reply, a thread reply also sent to the channel, a forum post's
//! title and tags), threads' summaries, link cards, and resync's deltas
//! here; edits, deletes, reactions and pins (7.1, 7.3, 7.5: `changes`);
//! saved items and scheduled messages (7.5: `keeping`); drafts (6.4:
//! `drafts`); held messages, a workspace's numbers, typing and search
//! (10.4, 4.6, 8.2, 12.2: `moderation`). The contract owns each rule and
//! each word; these are the shapes the app keeps.

mod changes;
mod drafts;
mod keeping;
mod moderation;

use kizuna_contract_conversation::forums as forum_rules;

pub use self::changes::{
    MessageGone, MessageRevision, Pin, PinChange, ReactionChange, Reactors, ReactorsQuery,
    Revisions, RevisionsQuery, check_emoji,
};
pub use self::drafts::{Draft, DraftChange, DraftHead, DraftPushed, DraftUpdate};
pub use self::keeping::{
    SavedChange, SavedEntry, SavedItem, SavedPage, SavedQuery, SavedUpdate, ScheduledId,
    ScheduledMessage, ScheduledStatus, check_reschedule_at, check_send_at,
};
pub use self::moderation::{
    HeldId, HeldMessage, HeldPage, HeldQuery, HeldStatus, MessageHit, MessageMatches, SearchQuery,
    Typing, WorkspaceStats,
};
use super::body::Formatted;
use super::media::{AttachmentId, limits as media_rules};
use super::{ChannelHead, ChannelId, ChatMessage, ForumTagId, MessageId, PersonId};

/// Limits and the server's words for messaging's commands (7.x–12.2), for
/// forms to check before sending and to show what the server would.
pub mod limits {
    pub use super::drafts::MALFORMED;
    pub use kizuna_contract_messaging::drafts::{
        CANNOT_DRAFT, DRAFT_FULL, DRAFT_UPDATE_MAX, DRAFTS_MAX,
    };
    pub use kizuna_contract_messaging::edits::{
        CANNOT_DELETE, CANNOT_EDIT, REVISIONS_PAGE_DEFAULT, REVISIONS_PAGE_MAX,
    };
    pub use kizuna_contract_messaging::held::{
        BLOCKED, HELD_PAGE_DEFAULT, HELD_PAGE_MAX, NO_REVIEW, REVIEWED_ALREADY, SLOWED,
    };
    pub use kizuna_contract_messaging::pins::{CANNOT_PIN, PINS_MAX, TOO_MANY_PINS};
    pub use kizuna_contract_messaging::reactions::{
        CANNOT_REACT, EMOJI_MAX, NOT_AN_EMOJI, REACTIONS_MAX, REACTORS_PAGE_DEFAULT,
        REACTORS_PAGE_MAX, TOO_MANY_REACTIONS,
    };
    pub use kizuna_contract_messaging::saved::{
        BAD_REMIND_AT, CANNOT_SAVE, REMIND_AHEAD_MAX_MS, SAVED_MAX, SAVED_PAGE_DEFAULT,
        SAVED_PAGE_MAX, TOO_MANY_SAVED,
    };
    pub use kizuna_contract_messaging::scheduled::{
        BAD_SEND_AT, CANNOT_SCHEDULE, NOT_SCHEDULED, SCHEDULED_MAX, SEND_AT_MAX_AHEAD_MS,
        SEND_AT_MIN_AHEAD_MS, TOO_MANY_SCHEDULED,
    };
    pub use kizuna_contract_messaging::search::{
        BAD_CURSOR, LIMIT_DEFAULT as SEARCH_LIMIT_DEFAULT, LIMIT_MAX as SEARCH_LIMIT_MAX,
        NOTHING_TO_FIND, QUERY_MAX as SEARCH_QUERY_MAX, QUERY_TOO_LONG, SEARCH_DOWN,
    };
    pub use kizuna_contract_messaging::stats::NO_STATS;
    pub use kizuna_contract_messaging::threads::RECENT_AUTHORS_MAX;
    pub use kizuna_contract_messaging::typing::{TYPING_EXPIRES_MS, TYPING_THROTTLE_MS};
    pub use kizuna_contract_messaging::{
        DELTAS_CURSORS_MAX, MENTIONS_MAX, SAVED_IN_CHANNEL_MAX, TOO_MANY_MENTIONS,
    };
}

/// What a send carries besides its words (`messaging.send_message`): a
/// reply (7.2), a thread reply also sent to the channel (9.3), a new
/// forum post's title and tags (9.5), or files uploaded in its channel
/// (11.1). The default is a plain message.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SendOptions {
    /// Reply to this message of the same channel.
    pub reply_to: Option<MessageId>,
    /// In a thread: a copy goes in its channel too (ignored elsewhere).
    pub also_to_channel: bool,
    /// To a forum: the first message of a new post with this title and
    /// tags (a forum takes nothing else).
    pub new_post: Option<NewPost>,
    /// Files uploaded in its channel's composer, ready and not sent yet
    /// (11.1): at most [`media_rules::ATTACHMENTS_MAX`], each once. With
    /// files the words may be left out ([`body_with_files`]).
    pub files: Vec<AttachmentId>,
    /// The words formatted (F-C31, the composer's): sent as the wire
    /// body's blocks, with the plain text written from them
    /// ([`Formatted::text`]). `None`: plain words. Checked with the words
    /// ([`super::words_to_send`]); one that turns out plain goes as plain
    /// text (this is `None` again by the time it is sent).
    pub formatted: Option<Formatted>,
}

/// A new forum post (9.5): its title and some of the forum's tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPost {
    /// The contract's title rules (one line, not empty, at most
    /// [`forum_rules::POST_TITLE_MAX`] characters).
    pub title: String,
    /// At most [`forum_rules::POST_TAGS_MAX`].
    pub tags: Vec<ForumTagId>,
}

impl SendOptions {
    /// A reply to `message`.
    #[must_use]
    pub fn reply_to(message: MessageId) -> Self {
        Self {
            reply_to: Some(message),
            ..Self::default()
        }
    }

    /// Checked by the contract's rules (a post's title and its number of
    /// tags; at most [`media_rules::ATTACHMENTS_MAX`] files, none twice,
    /// as the server checks them); which messages, threads, forums, tags
    /// and files exist is the server's to say.
    ///
    /// # Errors
    /// The rule broken, in the server's words: a file named twice is the
    /// server's [`limits::MALFORMED`].
    pub fn check(&self) -> Result<(), &'static str> {
        if let Some(post) = &self.new_post {
            forum_rules::post_title(&post.title)?;
            if post.tags.len() > forum_rules::POST_TAGS_MAX {
                return Err(forum_rules::TOO_MANY_POST_TAGS);
            }
        }
        if self.files.len() > media_rules::ATTACHMENTS_MAX {
            return Err(media_rules::TOO_MANY_ATTACHMENTS);
        }
        let mut seen = std::collections::HashSet::with_capacity(self.files.len());
        if !self.files.iter().all(|f| seen.insert(*f)) {
            return Err(limits::MALFORMED);
        }
        Ok(())
    }
}

/// A send's words as kept (`messaging.send_message`, the server's
/// `formatting::checked`): the body rule
/// ([`messages::body`](super::messages::body)), except that a send with
/// files (`has_files`) may have none (blank words become an empty body).
///
/// # Errors
/// The body rule broken, in the server's words.
pub fn body_with_files(raw: &str, has_files: bool) -> Result<String, &'static str> {
    if has_files && raw.trim().is_empty() {
        return Ok(String::new());
    }
    super::messages::body(raw)
}

/// One emoji's reactions on a message: the catalog's `Message.reaction_summary`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionCount {
    pub emoji: String,
    pub count: u32,
    /// The person is one of them.
    pub me: bool,
}

/// A link's card under a message (11.3; the catalog's `Unfurl`, kept on
/// its message as the server sends it): what the page says of itself,
/// without images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCard {
    /// The link as the message has it.
    pub url: String,
    pub site: String,
    pub title: String,
    pub description: String,
}

/// A message's cards changed (`messaging.link_cards_updated`): all of
/// them now; empty: none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCards {
    pub channel: ChannelId,
    pub message: MessageId,
    pub seq: u64,
    pub cards: Vec<LinkCard>,
}

/// A thread under a message, as the message list shows it (9.3): "12
/// replies · last 3m ago" and who replied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSummary {
    /// The thread's own channel.
    pub thread: ChannelId,
    /// The channel the thread is in.
    pub channel: ChannelId,
    /// The message it is under.
    pub root: MessageId,
    pub reply_count: u32,
    /// 0: no reply yet.
    pub last_reply_at_ms: i64,
    /// The last few who replied, newest first (at most
    /// [`limits::RECENT_AUTHORS_MAX`]).
    pub recent_authors: Vec<PersonId>,
    pub last_message_seq: u64,
}

/// A thread was made under a message (`messaging.thread_started`): the
/// message now has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadStart {
    pub channel: ChannelId,
    pub message: MessageId,
    pub thread: ChannelId,
    pub seq: u64,
}

/// Where the app is in one channel, for resync
/// (`messaging.fetch_channel_deltas`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelCursor {
    pub channel: ChannelId,
    /// The last seq the app has everything up to (0: nothing yet).
    pub last_seq: u64,
    /// Open (or recently): what changed is wanted, not just the head.
    pub open: bool,
}

/// One channel that moved on past its cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelDelta {
    /// The channel's head now.
    pub head: ChannelHead,
    /// An open channel: every message after the cursor, ascending.
    pub messages: Vec<ChatMessage>,
    /// An open channel whose gap can't be filled: load its newest page
    /// afresh.
    pub reload: bool,
    /// The originals `messages`' replies quote that aren't among them.
    pub quoted: Vec<ChatMessage>,
    /// Older messages that changed after the cursor, as they are now.
    pub updated: Vec<ChatMessage>,
    /// The summaries of the threads under `messages` and `updated`.
    pub threads: Vec<ThreadSummary>,
    /// Which of `messages` and `updated` you saved (7.5), as
    /// [`History::saved`](crate::backend::History::saved).
    pub saved: Vec<SavedItem>,
    /// The roots of the threads in `threads` you follow (G107), as
    /// [`History::followed`](crate::backend::History::followed).
    pub followed: Vec<MessageId>,
}

/// Resync's answer: the channels that moved on, in the order asked, and
/// those refused (malformed, unknown or not the person's to see).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChannelDeltas {
    pub channels: Vec<ChannelDelta>,
    pub refused: Vec<ChannelId>,
    /// Every saved item of yours in each open channel asked about (G37),
    /// moved on or not: any other message of it you hold isn't saved. A
    /// channel with more than `SAVED_IN_CHANNEL_MAX` is left out (and an
    /// older server sends none).
    pub saved: Vec<ChannelSaved>,
}

/// Every saved item of yours in one channel ([`ChannelDeltas::saved`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSaved {
    pub channel: ChannelId,
    pub items: Vec<SavedItem>,
}

#[cfg(test)]
mod tests;
