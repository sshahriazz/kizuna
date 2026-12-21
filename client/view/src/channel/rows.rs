//! The rows of a channel's message list (docs/04 §9.6), as plain data:
//! what each shows, what it is known by ([`RowKey`]) and what screen
//! readers hear for it (`a11y_label`, §11.3).

use std::sync::Arc;

use kizuna_client_core::backend::{AttachmentId, ChannelId, LinkCard, MessageId, PersonId};
use kizuna_client_store::{LocalId, People};

use super::attachments::AttachmentView;
use super::words;
use crate::body::{BodyForm, Mention};

/// What a row is known by: the list keeps a row's measured height, fade
/// and keyboard place by it (K7), so a row keeps its key for as long as
/// the view lives, through every change of what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKey {
    /// Above the oldest loaded message: older ones loading, the start of
    /// the channel, or older ones that couldn't load.
    Top,
    /// The day divider above day `.0` (days since 1970-01-01 in the
    /// person's time zone). Each day has one: a later message on an
    /// earlier day (a clock running behind) stays under the day before.
    Day(i64),
    /// The "New messages" divider (one at most).
    NewMessages,
    /// A message, by the server's id.
    Message(MessageId),
    /// A message of yours by the id it had on its way: kept once the
    /// server has it ([`super::ChannelView::sent`]), while the view lives.
    Local(LocalId),
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelRow {
    Top(TopRow),
    Day(DayRow),
    NewMessages(NewMessagesRow),
    /// A message: a person's, a tombstone, or one of yours on its way.
    /// Shared: a row unchanged since the last build is the same row (a
    /// pointer copy, compared by pointer first).
    Message(Arc<MessageRow>),
    /// What happened in the channel (joins, pins).
    System(Arc<SystemRow>),
}

impl ChannelRow {
    /// What the row is known by.
    #[must_use]
    pub fn key(&self) -> RowKey {
        match self {
            Self::Top(_) => RowKey::Top,
            Self::Day(row) => RowKey::Day(row.day),
            Self::NewMessages(_) => RowKey::NewMessages,
            Self::Message(row) => row.key,
            Self::System(row) => row.key,
        }
    }

    /// What screen readers hear for the row (K7's `Row::label`).
    #[must_use]
    pub fn a11y_label(&self) -> &str {
        match self {
            Self::Top(row) => &row.a11y_label,
            Self::Day(row) => &row.a11y_label,
            Self::NewMessages(row) => &row.a11y_label,
            Self::Message(row) => &row.a11y_label,
            Self::System(row) => &row.a11y_label,
        }
    }
}

/// The top of the loaded run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    /// An older page is on its way (`Intent::LoadOlder` sent it).
    Loading,
    /// The older page failed: Try again sends `Intent::LoadOlder`.
    Failed,
    /// The channel's first message is loaded.
    Start,
}

/// The row above the oldest loaded message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopRow {
    pub edge: Edge,
    /// "Loading older messages…", "Couldn't load older messages.", "This
    /// is the start of #general."
    pub text: String,
    /// Offer Try again ([`Edge::Failed`]).
    pub retry: bool,
    pub a11y_label: String,
}

/// A day divider (§9.6): "Today", "Yesterday", "Monday", "Wednesday, 18
/// November".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayRow {
    /// Days since 1970-01-01 in the person's time zone.
    pub day: i64,
    pub label: String,
    pub a11y_label: String,
}

/// The "New messages" divider: the first unread message follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMessagesRow {
    pub label: String,
    pub a11y_label: String,
}

/// Someone a row shows: an author, a replier in a thread's faces. What
/// the kit's `Person` is made from (the hue comes from the id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    pub id: PersonId,
    /// Their display name, else @username, else "Someone".
    pub name: String,
    /// Their picture (`None`: their initials).
    pub picture: Option<AttachmentId>,
    /// The picture colour they chose, 0 to 15 (`None`: from the id).
    pub colour: Option<u32>,
    /// It is you: your own hue (`avatar-self`, `name-self`).
    pub you: bool,
}

impl Face {
    /// Person `id` as `people` knows them (`me`: who you are).
    #[must_use]
    pub fn of(people: &People, me: Option<PersonId>, id: PersonId) -> Self {
        let profile = people.get(id);
        Self {
            id,
            name: people.name(id),
            picture: profile.and_then(|p| p.avatar),
            colour: profile.and_then(|p| p.picture_colour),
            you: me == Some(id),
        }
    }
}

/// A message's time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeLabel {
    /// In the name line: "09:14", "Yesterday 17:42".
    pub label: String,
    /// In a continuation's avatar column, on hover: "09:14".
    pub gutter: String,
    /// The tooltip: "Tuesday, 8 December 2026, 17:42".
    pub full: String,
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// What its author wrote, as the kit draws it: the render form, shared
    /// with the store's message, never parsed here (C31). A body of only
    /// emoji is drawn jumbo (`BodyForm::only_emoji`).
    Form(Arc<BodyForm>),
    /// A tombstone: "Message deleted".
    Deleted,
    /// Its key is gone: "This message can't be shown."
    Unreadable,
}

impl Content {
    /// The fixed words shown in the body's place, if any.
    #[must_use]
    pub fn words(&self) -> Option<&'static str> {
        match self {
            Self::Form(_) => None,
            Self::Deleted => Some(words::DELETED),
            Self::Unreadable => Some(words::UNREADABLE),
        }
    }
}

/// A mention's words, for the kit's pill (`Span::Mention` in the form).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionName {
    pub mention: Mention,
    /// "@Mei Chen", "@design", "#launch", "@here", "@channel".
    pub words: String,
    /// It pings you.
    pub you: bool,
}

/// "(edited)" after the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub label: String,
    /// Its tooltip: when, in full.
    pub full: String,
}

/// The line above a reply's body (§9.6 "Reply quote"); the whole line
/// jumps to the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyQuote {
    /// The original.
    pub to: MessageId,
    /// Its author's name (`None`: deleted, or not loaded).
    pub author: Option<String>,
    /// Its words on one line, or why there are none ("Original message
    /// deleted").
    pub text: String,
    /// The original was deleted.
    pub gone: bool,
    /// "Replying to Aiko: the deploy is green".
    pub a11y_label: String,
}

/// One emoji's chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    /// As the server has it (the kit names it, or shows an unknown one as
    /// text, §8.8.5).
    pub emoji: String,
    /// Exact; the kit writes it ("1.2k") and reads it ("1,204").
    pub count: u32,
    /// Yours is among them: the chip is pressed.
    pub mine: bool,
    /// Pressing it adds or takes back yours (where you can't react, only
    /// your own chip does).
    pub toggles: bool,
}

/// The add chip, last in the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddReaction {
    /// Opens the picker.
    Offered,
    /// Disabled at the most different emoji a message takes, saying why.
    Full { why: String },
    /// You can't react in this channel: no add chip.
    NotAllowed,
}

/// The reactions bar (§9.6), when the message has any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reactions {
    /// In the order they first came.
    pub chips: Vec<Reaction>,
    pub add: AddReaction,
    /// The toolbar's name ("Reactions").
    pub a11y_label: String,
    /// What the row's label says of them: "3 reactions: 🎉 12, you
    /// reacted; ❤️ 4; 👀 1" (screen readers speak each emoji's name).
    pub summary: String,
}

/// The line under a message with a thread (§9.6 "Thread summary").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadLine {
    /// What opening it shows.
    pub thread: ChannelId,
    /// Up to three who replied, newest first.
    pub faces: Vec<Face>,
    /// "3 replies".
    pub count_label: String,
    /// "Last reply 2 h ago" (empty when not known).
    pub last_label: String,
    /// "3 replies, last reply 2 hours ago".
    pub a11y_label: String,
}

/// Where a message is on its way to the channel (§9.6's row states).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendState {
    /// Someone else's, in the channel.
    Posted,
    /// Yours, and the server has it: the sent check.
    Sent,
    /// Yours, on its way: the fresh tint, then "Sending…" after
    /// `delay-pending` (the kit's timing).
    Sending,
    /// Yours, written offline: "Will send when you're back online".
    Queued,
    /// Yours, refused: "Couldn't send.", Try again and Delete; `why` for
    /// its details.
    Failed { why: String },
    /// Yours, held for a moderator's review.
    Held,
    /// Yours, a moderator turned it down (why, if they said): Delete.
    Rejected { why: String },
}

impl SendState {
    /// The note under the body, if any.
    #[must_use]
    pub fn note(&self) -> Option<&'static str> {
        match self {
            Self::Posted | Self::Sent => None,
            Self::Sending => Some(words::SENDING),
            Self::Queued => Some(words::QUEUED),
            Self::Failed { .. } => Some(words::FAILED),
            Self::Held => Some(words::HELD),
            Self::Rejected { .. } => Some(words::REJECTED),
        }
    }

    /// What the row's label adds: "sending", "couldn't send".
    #[must_use]
    pub fn spoken(&self) -> Option<&'static str> {
        match self {
            Self::Posted | Self::Sent => None,
            Self::Sending => Some(words::SENDING_SPOKEN),
            Self::Queued => Some(words::QUEUED_SPOKEN),
            Self::Failed { .. } => Some(words::FAILED_SPOKEN),
            Self::Held => Some(words::HELD_SPOKEN),
            Self::Rejected { .. } => Some(words::REJECTED_SPOKEN),
        }
    }

    /// The server doesn't have it (yet, or at all).
    #[must_use]
    pub fn on_its_way(&self) -> bool {
        !matches!(self, Self::Posted | Self::Sent)
    }
}

/// A message row (§9.6 "Message row").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRow {
    pub key: RowKey,
    /// The server's id, for actions on it (`None`: on its way).
    pub id: Option<MessageId>,
    /// Yours on its way: Retry and Delete take this.
    pub local: Option<LocalId>,
    pub author: Face,
    /// The first of a run: avatar and name line; else a continuation.
    pub first_in_group: bool,
    pub time: TimeLabel,
    pub content: Content,
    /// The words of each mention in the body, each once.
    pub mentions: Vec<MentionName>,
    pub edited: Option<Edited>,
    pub reply: Option<ReplyQuote>,
    pub link_cards: Vec<LinkCard>,
    /// The files sent with it, in the order attached (`attachments`).
    pub attachments: Vec<AttachmentView>,
    pub reactions: Option<Reactions>,
    pub thread: Option<ThreadLine>,
    /// A thread reply also sent to the channel: the thread it came from.
    pub from_thread: Option<ChannelId>,
    pub state: SendState,
    pub pinned: bool,
    /// Saved by you (`bookmark` after the time), as far as this device
    /// knows (the store's `Saved::is_saved`).
    pub saved: bool,
    /// Adding a reaction here, with or without reactions yet: the hover
    /// toolbar's `add-reaction`, the More menu's and + (§8.8.5).
    pub react: AddReaction,
    /// You may post here: the hover toolbar's Reply, Reply in thread and Edit are offered
    /// (otherwise disabled, saying why).
    pub post: bool,
    /// It pings you (a mention of you, @here, @channel, a role of yours,
    /// a reply to you): `mention-bg` and the bar.
    pub mentions_you: bool,
    /// Offer the hover toolbar and its actions (not for a tombstone).
    pub actions: bool,
    /// "Mei Chen, 10:42, Hello, edited, 2 reactions: 🎉 3, you reacted;
    /// 👀 1, 3 replies, last reply 2 hours ago". A continuation says its
    /// author too: each item stands alone for a screen reader.
    pub a11y_label: String,
}

/// What a system message tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemEvent {
    /// Someone joined (`user-plus`).
    Joined,
    /// Someone pinned a message (`pin`); it may be gone since.
    Pinned { message: MessageId },
}

/// A piece of a system message's sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemPart {
    /// A person (`text-primary`; opens their profile).
    Name {
        person: PersonId,
        name: String,
    },
    Text(String),
    /// A link to a message (jumps to it).
    Link {
        message: MessageId,
        text: String,
    },
}

/// A system message (§9.6): no name line, the event's icon in the avatar
/// column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemRow {
    pub key: RowKey,
    pub id: MessageId,
    pub event: SystemEvent,
    /// "Ada joined #general."
    pub parts: Vec<SystemPart>,
    pub time: TimeLabel,
    /// "Ada joined #general, 10:40".
    pub a11y_label: String,
}
