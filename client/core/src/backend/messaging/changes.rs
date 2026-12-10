//! Changes to messages already sent: edits and deletes with their earlier
//! words (slice 7.1), reactions and who reacted (7.3), pins (7.5).

use kizuna_contract_messaging::reactions as reaction_rules;

use crate::backend::{ChannelId, ChatMessage, MessageId, PersonId};

/// A message deleted (`messaging.message_deleted`): a tombstone in its
/// place from now on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageGone {
    pub channel: ChannelId,
    pub message: MessageId,
}

/// Which earlier words `messaging.fetch_revisions` asks for: newest first,
/// a page at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevisionsQuery {
    pub channel: ChannelId,
    pub message: MessageId,
    /// The next page: older than this revision.
    pub before: Option<u32>,
    /// 0: [`super::limits::REVISIONS_PAGE_DEFAULT`]; at most
    /// [`super::limits::REVISIONS_PAGE_MAX`].
    pub limit: u32,
}

/// A message's earlier words (the catalog's `MessageRevision`): the
/// "(edited)" popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRevision {
    /// 1 is as first sent, then 2, … without gaps.
    pub revision: u32,
    /// `None`: its key is gone (it can't be shown).
    pub text: Option<String>,
    /// When they were replaced (Unix ms).
    pub replaced_at_ms: i64,
}

/// A page of a message's earlier words, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Revisions {
    pub revisions: Vec<MessageRevision>,
    /// Older ones exist.
    pub more: bool,
}

/// Someone's reaction came or went (`messaging.reaction_added`,
/// `messaging.reaction_removed`): the emoji's count now (0: gone from the
/// message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionChange {
    pub channel: ChannelId,
    pub message: MessageId,
    pub emoji: String,
    /// Who reacted, or took theirs back.
    pub person: PersonId,
    pub count: u32,
}

/// Which reactors `messaging.fetch_reactions` asks for: one emoji's on one
/// message, in id order, a page at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactorsQuery {
    pub channel: ChannelId,
    pub message: MessageId,
    pub emoji: String,
    /// The next page: after this person.
    pub after: Option<PersonId>,
    /// 0: [`super::limits::REACTORS_PAGE_DEFAULT`]; at most
    /// [`super::limits::REACTORS_PAGE_MAX`].
    pub limit: u32,
}

/// Who reacted with one emoji (the catalog's `Reaction`): the reaction
/// chip's tooltip.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reactors {
    /// In id order.
    pub people: Vec<PersonId>,
    /// More after the last one.
    pub more: bool,
}

/// `emoji` if it can be one reaction (the contract's rule: 1 to
/// [`super::limits::EMOJI_MAX`] characters, no spaces or control
/// characters, not plain text).
///
/// # Errors
/// [`super::limits::NOT_AN_EMOJI`].
pub fn check_emoji(emoji: &str) -> Result<&str, &'static str> {
    reaction_rules::emoji(emoji)
}

/// A pinned message as the pins panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub message: ChatMessage,
    /// `None`: their profile is gone.
    pub pinned_by: Option<PersonId>,
    pub pinned_at_ms: i64,
}

/// A message pinned or unpinned (`messaging.message_pinned`,
/// `messaging.message_unpinned`), with the channel's pin count now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinChange {
    pub channel: ChannelId,
    pub message: MessageId,
    /// Who pinned or unpinned it.
    pub person: PersonId,
    pub pin_count: u32,
    pub seq: u64,
}
