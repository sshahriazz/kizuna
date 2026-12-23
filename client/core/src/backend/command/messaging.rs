//! Messaging's commands and replies: subscribing to channels, sending,
//! pages of history and resync (6.x, 2.4), edits, reactions and pins
//! (7.x), saved and scheduled messages, drafts, held messages, typing,
//! a workspace's numbers and search (C22).

use super::{Command, Reply};
use crate::backend::{
    ChannelCursor, ChannelDeltas, ChannelId, Draft, DraftChange, DraftHead, Formatted, HeldId,
    HeldMessage, HeldPage, HeldQuery, History, MessageId, MessageMatches, Pin, Reactors,
    ReactorsQuery, Revisions, RevisionsQuery, SavedChange, SavedPage, SavedQuery, SavedUpdate,
    ScheduledId, ScheduledMessage, SearchQuery, SendOptions, WorkspaceId, WorkspaceStats,
};

/// What the app asks messaging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessagingCommand {
    /// Receive these channels' messages live, replacing the set this
    /// connection had (`messaging.subscribe_channels`, slice 6.1; at most
    /// [`messages::SUBSCRIBE_MAX`](crate::backend::messages::SUBSCRIBE_MAX)).
    SubscribeChannels { channels: Vec<ChannelId> },
    /// Post `text` in `channel` (`messaging.send_message`; needs post): a
    /// channel, DM or thread, or a forum with
    /// [`SendOptions::new_post`]. Check `text` with
    /// [`messages::body`](crate::backend::messages::body) and `options`
    /// with [`SendOptions::check`] first. The command id is its
    /// idempotency key.
    SendMessage {
        channel: ChannelId,
        text: String,
        options: SendOptions,
    },
    /// A page of `channel`'s messages from `anchor`
    /// (`messaging.fetch_history`, slice 6.2; needs see). `limit` 0 means
    /// [`messages::HISTORY_PAGE_MAX`](crate::backend::messages::HISTORY_PAGE_MAX),
    /// the most a page holds.
    FetchHistory {
        channel: ChannelId,
        anchor: HistoryAnchor,
        limit: u32,
    },
    /// What changed past each cursor, in one round trip
    /// (`messaging.fetch_channel_deltas`, slice 2.4; at most
    /// [`limits::DELTAS_CURSORS_MAX`](crate::backend::messaging::limits::DELTAS_CURSORS_MAX)).
    FetchChannelDeltas { cursors: Vec<ChannelCursor> },
    /// New words for the person's own message (`messaging.edit_message`,
    /// slice 7.1), checked as a send's: `text`, or `formatted` (sent as
    /// the wire body's blocks, `text` its plain text: F-C31).
    EditMessage {
        channel: ChannelId,
        message: MessageId,
        text: String,
        formatted: Option<Formatted>,
    },
    /// Delete a message: the person's own, or any with manage_messages
    /// (`messaging.delete_message`).
    DeleteMessage {
        channel: ChannelId,
        message: MessageId,
    },
    /// A page of a message's earlier words (`messaging.fetch_revisions`).
    FetchRevisions(RevisionsQuery),
    /// React with `emoji` (`messaging.add_reaction`, slice 7.3; checked by
    /// [`check_emoji`](crate::backend::check_emoji)).
    AddReaction {
        channel: ChannelId,
        message: MessageId,
        emoji: String,
    },
    /// Take the person's `emoji` back (`messaging.remove_reaction`).
    RemoveReaction {
        channel: ChannelId,
        message: MessageId,
        emoji: String,
    },
    /// Who reacted with one emoji, a page (`messaging.fetch_reactions`).
    FetchReactions(ReactorsQuery),
    /// Pin a message in its channel (`messaging.pin_message`, slice 7.5;
    /// needs pin).
    PinMessage {
        channel: ChannelId,
        message: MessageId,
    },
    /// Unpin it (`messaging.unpin_message`).
    UnpinMessage {
        channel: ChannelId,
        message: MessageId,
    },
    /// The channel's pinned messages, newest pin first
    /// (`messaging.fetch_pins`).
    FetchPins { channel: ChannelId },
    /// Save, unsave, remind or mark done (`messaging.set_saved`, slice
    /// 7.5; checked by [`SavedChange::check`]).
    SetSaved(SavedChange),
    /// A page of the person's saved messages (`messaging.fetch_saved`).
    FetchSaved(SavedQuery),
    /// Send `text` to `channel` at `send_at_ms`
    /// (`messaging.schedule_message`; checked by
    /// [`check_send_at`](crate::backend::check_send_at)).
    ScheduleMessage {
        channel: ChannelId,
        text: String,
        /// Its formatted body, as a send's ([`SendOptions::formatted`]).
        formatted: Option<Formatted>,
        send_at_ms: i64,
    },
    /// Send it at another time (`messaging.reschedule_message`).
    RescheduleMessage { id: ScheduledId, send_at_ms: i64 },
    /// Don't send it (`messaging.cancel_scheduled_message`).
    CancelScheduledMessage { id: ScheduledId },
    /// The person's messages waiting to be sent, soonest first
    /// (`messaging.fetch_scheduled`).
    FetchScheduled,
    /// A page of `workspace`'s held messages, oldest first
    /// (`messaging.fetch_held_messages`, slice 10.4; manage_messages).
    FetchHeldMessages(HeldQuery),
    /// Approve (post it) or reject a held message
    /// (`messaging.review_held_message`); `reason` may be empty.
    ReviewHeldMessage {
        id: HeldId,
        approve: bool,
        reason: String,
    },
    /// The person is typing in `channel` (`messaging.start_typing`, slice
    /// 8.2): sent at most once per
    /// [`limits::TYPING_THROTTLE_MS`](crate::backend::messaging::limits::TYPING_THROTTLE_MS).
    StartTyping { channel: ChannelId },
    /// A change to the person's draft in a channel
    /// (`messaging.update_draft`, slice 6.4; checked by
    /// [`DraftChange::check`]).
    UpdateDraft(DraftChange),
    /// Where each of the person's drafts is (`messaging.fetch_drafts`).
    FetchDrafts,
    /// One draft's updates after `after_seq` (`messaging.fetch_draft`; 0:
    /// all).
    FetchDraft { channel: ChannelId, after_seq: u64 },
    /// `workspace`'s numbers for its overview
    /// (`messaging.fetch_workspace_stats`, slice 4.6; admins).
    FetchWorkspaceStats { workspace: WorkspaceId },
    /// Messages the person can see that match, newest first
    /// (`messaging.search_messages`, slice 12.2; checked by
    /// [`SearchQuery::check`]).
    SearchMessages(SearchQuery),
}

/// Where a page of history starts ([`MessagingCommand::FetchHistory`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAnchor {
    /// The newest messages.
    Latest,
    /// Messages with a smaller seq (scrolling up).
    Before(u64),
    /// Messages with a larger seq (scrolling down; catching up).
    After(u64),
    /// That seq and the messages either side of it.
    AroundSeq(u64),
    /// That message and the messages either side of it.
    AroundId(MessageId),
}

/// Messaging's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessagingReply {
    /// The channels this connection now receives, in the order asked, and
    /// those refused (unknown, or not visible to the person).
    Subscribed {
        channels: Vec<ChannelId>,
        refused: Vec<ChannelId>,
    },
    /// The message just posted ([`MessagingCommand::SendMessage`]): its
    /// id, place and time; the body is what was sent.
    MessageSent {
        id: MessageId,
        seq: u64,
        created_at_ms: i64,
        /// Where it went: the channel asked, or a new forum post's.
        channel: ChannelId,
        /// Slow mode (10.4): the earliest the person may post there again.
        next_post_at_ms: Option<i64>,
    },
    /// The message was held by the workspace's word filter until a
    /// moderator looks ([`MessagingCommand::SendMessage`], 10.4): nobody
    /// else sees it yet; approved, it is posted as a new message.
    MessageHeld { id: HeldId, created_at_ms: i64 },
    /// A page of a channel's messages ([`MessagingCommand::FetchHistory`]).
    History(History),
    /// What changed past the cursors
    /// ([`MessagingCommand::FetchChannelDeltas`]).
    Deltas(ChannelDeltas),
    /// The message's words now ([`MessagingCommand::EditMessage`]);
    /// `changed` false: they were already these.
    Edited {
        changed: bool,
        seq: u64,
        edited_at_ms: i64,
    },
    /// Deleted ([`MessagingCommand::DeleteMessage`]); `changed` false: it
    /// already was.
    Deleted { changed: bool, seq: u64 },
    /// A page of earlier words ([`MessagingCommand::FetchRevisions`]).
    Revisions(Revisions),
    /// The emoji's count now ([`MessagingCommand::AddReaction`],
    /// `RemoveReaction`); `changed` false: the person's reaction already
    /// was (or wasn't) there.
    Reacted { changed: bool, seq: u64, count: u32 },
    /// Who reacted ([`MessagingCommand::FetchReactions`]).
    Reactors(Reactors),
    /// The channel's pin count now ([`MessagingCommand::PinMessage`],
    /// `UnpinMessage`); `changed` false: it already was (or wasn't).
    Pinned {
        changed: bool,
        seq: u64,
        pin_count: u32,
    },
    /// The channel's pins, newest first ([`MessagingCommand::FetchPins`]).
    Pins(Vec<Pin>),
    /// The saved item now ([`MessagingCommand::SetSaved`]).
    Saved(SavedUpdate),
    /// A page of saved messages ([`MessagingCommand::FetchSaved`]).
    SavedPage(SavedPage),
    /// The scheduled message now ([`MessagingCommand::ScheduleMessage`],
    /// `RescheduleMessage`, `CancelScheduledMessage`).
    Scheduled(ScheduledMessage),
    /// The person's waiting messages, soonest first
    /// ([`MessagingCommand::FetchScheduled`]).
    ScheduledList(Vec<ScheduledMessage>),
    /// A page of held messages ([`MessagingCommand::FetchHeldMessages`]).
    HeldPage(HeldPage),
    /// The held message as decided
    /// ([`MessagingCommand::ReviewHeldMessage`]), boxed: kept out of every
    /// event's size.
    Held(Box<HeldMessage>),
    /// Heard ([`MessagingCommand::StartTyping`]).
    Typed,
    /// The draft's update kept as `seq`
    /// ([`MessagingCommand::UpdateDraft`]); `compact`: send a snapshot
    /// replacing what's there next.
    DraftSaved { seq: u64, compact: bool },
    /// Where each draft is ([`MessagingCommand::FetchDrafts`]).
    Drafts(Vec<DraftHead>),
    /// One draft's updates ([`MessagingCommand::FetchDraft`]).
    Draft(Draft),
    /// A workspace's numbers
    /// ([`MessagingCommand::FetchWorkspaceStats`]).
    WorkspaceStats(WorkspaceStats),
    /// Messages found ([`MessagingCommand::SearchMessages`]).
    Matches(MessageMatches),
}

impl From<MessagingCommand> for Command {
    fn from(command: MessagingCommand) -> Self {
        Self::Messaging(command)
    }
}

impl From<MessagingReply> for Reply {
    fn from(reply: MessagingReply) -> Self {
        Self::Messaging(reply)
    }
}
