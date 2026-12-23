//! Messaging's commands (6.x, C22): subscribing, history and resync,
//! sends, changes to messages, pins, saved and scheduled messages, held
//! messages, typing, drafts, a workspace's numbers and search.

use kizuna_client_core::backend::{
    ChannelCursor, ChannelId, Command, DraftChange, Formatted, HeldId, HeldQuery, HistoryAnchor,
    MessageId, MessagingCommand, ReactorsQuery, RevisionsQuery, SavedChange, SavedQuery,
    ScheduledId, SearchQuery, SendOptions, WorkspaceId,
};

fn messaging(command: MessagingCommand) -> Command {
    Command::Messaging(command)
}

/// `messaging.subscribe_channels`: receive these channels live.
pub(crate) fn subscribe(channels: Vec<ChannelId>) -> Command {
    messaging(MessagingCommand::SubscribeChannels { channels })
}

/// `messaging.fetch_history`: a full page of `channel` from `anchor`.
pub(crate) fn history(channel: ChannelId, anchor: HistoryAnchor) -> Command {
    messaging(MessagingCommand::FetchHistory {
        channel,
        anchor,
        limit: 0,
    })
}

/// `messaging.fetch_history` for `message` of `channel` alone (one message
/// around its id), with the thread under it.
pub(crate) fn one_message(channel: ChannelId, message: MessageId) -> Command {
    messaging(MessagingCommand::FetchHistory {
        channel,
        anchor: HistoryAnchor::AroundId(message),
        limit: 1,
    })
}

/// `messaging.fetch_channel_deltas`: what changed past each cursor.
pub(crate) fn channel_deltas(cursors: Vec<ChannelCursor>) -> Command {
    messaging(MessagingCommand::FetchChannelDeltas { cursors })
}

/// `messaging.send_message`: `text` (checked) to `channel` with `options`
/// (checked); Retry builds it again from what the store kept, and sends
/// it under its first id.
pub(crate) fn send_message(channel: ChannelId, text: String, options: SendOptions) -> Command {
    messaging(MessagingCommand::SendMessage {
        channel,
        text,
        options,
    })
}

/// `messaging.edit_message`: `text` (checked), formatted as `formatted`
/// when it is (F-C31).
pub(crate) fn edit_message(
    channel: ChannelId,
    message: MessageId,
    text: String,
    formatted: Option<Formatted>,
) -> Command {
    messaging(MessagingCommand::EditMessage {
        channel,
        message,
        text,
        formatted,
    })
}

/// `messaging.delete_message`.
pub(crate) fn delete_message(channel: ChannelId, message: MessageId) -> Command {
    messaging(MessagingCommand::DeleteMessage { channel, message })
}

/// `messaging.fetch_revisions`.
pub(crate) fn revisions(query: RevisionsQuery) -> Command {
    messaging(MessagingCommand::FetchRevisions(query))
}

/// `messaging.add_reaction` (`add`), or `messaging.remove_reaction`.
pub(crate) fn react(channel: ChannelId, message: MessageId, emoji: String, add: bool) -> Command {
    messaging(if add {
        MessagingCommand::AddReaction {
            channel,
            message,
            emoji,
        }
    } else {
        MessagingCommand::RemoveReaction {
            channel,
            message,
            emoji,
        }
    })
}

/// `messaging.fetch_reactions`.
pub(crate) fn reactors(query: ReactorsQuery) -> Command {
    messaging(MessagingCommand::FetchReactions(query))
}

/// `messaging.pin_message` (`pin`), or `messaging.unpin_message`.
pub(crate) fn pin(channel: ChannelId, message: MessageId, pin: bool) -> Command {
    messaging(if pin {
        MessagingCommand::PinMessage { channel, message }
    } else {
        MessagingCommand::UnpinMessage { channel, message }
    })
}

/// `messaging.fetch_pins`.
pub(crate) fn pins(channel: ChannelId) -> Command {
    messaging(MessagingCommand::FetchPins { channel })
}

/// `messaging.set_saved`.
pub(crate) fn set_saved(change: SavedChange) -> Command {
    messaging(MessagingCommand::SetSaved(change))
}

/// `messaging.fetch_saved`: a page of the list.
pub(crate) fn saved(query: SavedQuery) -> Command {
    messaging(MessagingCommand::FetchSaved(query))
}

/// `messaging.schedule_message`: `text` (checked) at `send_at_ms`.
pub(crate) fn schedule(
    channel: ChannelId,
    text: String,
    formatted: Option<Formatted>,
    send_at_ms: i64,
) -> Command {
    messaging(MessagingCommand::ScheduleMessage {
        channel,
        text,
        formatted,
        send_at_ms,
    })
}

/// `messaging.reschedule_message`.
pub(crate) fn reschedule(id: ScheduledId, send_at_ms: i64) -> Command {
    messaging(MessagingCommand::RescheduleMessage { id, send_at_ms })
}

/// `messaging.cancel_scheduled_message`.
pub(crate) fn cancel_scheduled(id: ScheduledId) -> Command {
    messaging(MessagingCommand::CancelScheduledMessage { id })
}

/// `messaging.fetch_scheduled`.
pub(crate) fn scheduled() -> Command {
    messaging(MessagingCommand::FetchScheduled)
}

/// `messaging.fetch_held_messages`: a page of a workspace's queue.
pub(crate) fn held(query: HeldQuery) -> Command {
    messaging(MessagingCommand::FetchHeldMessages(query))
}

/// `messaging.review_held_message`.
pub(crate) fn review_held(id: HeldId, approve: bool, reason: String) -> Command {
    messaging(MessagingCommand::ReviewHeldMessage {
        id,
        approve,
        reason,
    })
}

/// `messaging.start_typing`.
pub(crate) fn start_typing(channel: ChannelId) -> Command {
    messaging(MessagingCommand::StartTyping { channel })
}

/// `messaging.update_draft`.
pub(crate) fn update_draft(change: DraftChange) -> Command {
    messaging(MessagingCommand::UpdateDraft(change))
}

/// `messaging.fetch_drafts`.
pub(crate) fn drafts() -> Command {
    messaging(MessagingCommand::FetchDrafts)
}

/// `messaging.fetch_draft`: `channel`'s updates after `after_seq`.
pub(crate) fn draft(channel: ChannelId, after_seq: u64) -> Command {
    messaging(MessagingCommand::FetchDraft { channel, after_seq })
}

/// `messaging.fetch_workspace_stats`.
pub(crate) fn workspace_stats(workspace: WorkspaceId) -> Command {
    messaging(MessagingCommand::FetchWorkspaceStats { workspace })
}

/// `messaging.search_messages`.
pub(crate) fn search_messages(query: SearchQuery) -> Command {
    messaging(MessagingCommand::SearchMessages(query))
}
