//! Routing each messaging command to the part of the mock that answers it
//! (C22): sends (`sending`), changes (`changes`), keeping (`keeping`) and
//! moderation (`moderation`).

use super::MockBackend;
use crate::backend::{ApiError, CommandId, MessagingCommand, MessagingReply};

/// Whether `command` posts a message, so the send rate limit applies.
pub(super) fn is_send(command: &MessagingCommand) -> bool {
    use MessagingCommand as C;
    match command {
        C::SendMessage { .. } => true,
        C::SubscribeChannels { .. }
        | C::FetchHistory { .. }
        | C::FetchChannelDeltas { .. }
        | C::EditMessage { .. }
        | C::DeleteMessage { .. }
        | C::FetchRevisions(_)
        | C::AddReaction { .. }
        | C::RemoveReaction { .. }
        | C::FetchReactions(_)
        | C::PinMessage { .. }
        | C::UnpinMessage { .. }
        | C::FetchPins { .. }
        | C::SetSaved(_)
        | C::FetchSaved(_)
        | C::ScheduleMessage { .. }
        | C::RescheduleMessage { .. }
        | C::CancelScheduledMessage { .. }
        | C::FetchScheduled
        | C::FetchHeldMessages(_)
        | C::ReviewHeldMessage { .. }
        | C::StartTyping { .. }
        | C::UpdateDraft(_)
        | C::FetchDrafts
        | C::FetchDraft { .. }
        | C::FetchWorkspaceStats { .. }
        | C::SearchMessages(_) => false,
    }
}

impl MockBackend {
    pub(super) fn serve_messaging(
        &mut self,
        id: CommandId,
        command: &MessagingCommand,
    ) -> Result<MessagingReply, ApiError> {
        use MessagingCommand as C;
        match command {
            C::SubscribeChannels { channels } => self.subscribe(channels),
            C::SendMessage {
                channel,
                text,
                options,
            } => self.send_message(id, *channel, text, options),
            C::FetchHistory {
                channel,
                anchor,
                limit,
            } => self.fetch_history(*channel, anchor, *limit),
            C::FetchChannelDeltas { cursors } => self.channel_deltas(cursors),
            C::EditMessage {
                channel,
                message,
                text,
                formatted,
            } => self.edit_message(*channel, *message, text, formatted.as_ref()),
            C::DeleteMessage { channel, message } => self.delete_message(*channel, *message),
            C::FetchRevisions(query) => self.revisions(query),
            C::AddReaction {
                channel,
                message,
                emoji,
            } => self.react(true, *channel, *message, emoji),
            C::RemoveReaction {
                channel,
                message,
                emoji,
            } => self.react(false, *channel, *message, emoji),
            C::FetchReactions(query) => self.reactors(query),
            C::PinMessage { channel, message } => self.pin_message(true, *channel, *message),
            C::UnpinMessage { channel, message } => self.pin_message(false, *channel, *message),
            C::FetchPins { channel } => self.pins(*channel),
            C::SetSaved(change) => self.set_saved(change),
            C::FetchSaved(query) => Ok(self.fetch_saved(query)),
            C::ScheduleMessage {
                channel,
                text,
                formatted,
                send_at_ms,
            } => self.schedule(*channel, text, formatted.as_ref(), *send_at_ms),
            C::RescheduleMessage { id, send_at_ms } => self.reschedule(*id, Some(*send_at_ms)),
            C::CancelScheduledMessage { id } => self.reschedule(*id, None),
            C::FetchScheduled => Ok(self.fetch_scheduled()),
            C::FetchHeldMessages(query) => self.fetch_held(query),
            C::ReviewHeldMessage {
                id,
                approve,
                reason,
            } => self.review_held(*id, *approve, reason),
            C::StartTyping { channel } => self.start_typing(*channel),
            C::UpdateDraft(change) => self.update_draft(change),
            C::FetchDrafts => Ok(self.fetch_drafts()),
            C::FetchDraft { channel, after_seq } => Ok(self.fetch_draft(*channel, *after_seq)),
            C::FetchWorkspaceStats { workspace } => self.workspace_stats(*workspace),
            C::SearchMessages(query) => self.search_messages(query),
        }
    }
}
