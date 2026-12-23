//! Messaging on the wire: subscribing (slice 6.1) here; a message itself,
//! sending, history (6.2) and resync (2.4: `messages`), its body read into
//! its render form where the frame is decoded (C31: `rich`); edits, reactions
//! and pins (7.1, 7.3, 7.5: `changes`); saved and scheduled messages and
//! drafts (7.5, 6.4: `keeping`); held messages, a workspace's numbers,
//! typing and search (10.4, 4.6, 8.2, 12.2: `moderation`). This file
//! routes each command, answer and push to its file.

mod changes;
mod keeping;
mod messages;
mod moderation;
mod rich;

use kizuna_client_core::backend::{IdError, MessagingCommand, MessagingReply, Push};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_messaging::{self as messaging, drafts, held, link_cards, saved, scheduled};
use kizuna_contract_messaging::{edits, pins, reactions, threads, typing};

use super::ids::{all, id, to_wire};
use super::{Fault, Request, decode};

pub(super) fn request(command: &MessagingCommand) -> Request {
    use MessagingCommand as C;
    match command {
        C::SubscribeChannels { channels } => Request::new(
            messaging::SUBSCRIBE_CHANNELS,
            &messaging::SubscribeChannels {
                channel_ids: to_wire(channels),
            },
        ),
        C::SendMessage {
            channel,
            text,
            options,
        } => messages::send(*channel, text, options),
        C::FetchHistory {
            channel,
            anchor,
            limit,
        } => Request::new(
            messaging::FETCH_HISTORY,
            &messaging::FetchHistory {
                channel_id: channel.to_wire(),
                anchor: Some(messages::history_anchor(anchor)),
                limit: *limit,
            },
        ),
        C::FetchChannelDeltas { cursors } => messages::deltas_asked(cursors),
        C::EditMessage {
            channel,
            message,
            text,
            formatted,
        } => changes::edit(*channel, *message, text, formatted.as_ref()),
        C::DeleteMessage { channel, message } => changes::delete(*channel, *message),
        C::FetchRevisions(query) => changes::revisions_asked(query),
        C::AddReaction {
            channel,
            message,
            emoji,
        } => changes::react(true, *channel, *message, emoji),
        C::RemoveReaction {
            channel,
            message,
            emoji,
        } => changes::react(false, *channel, *message, emoji),
        C::FetchReactions(query) => changes::reactors_asked(query),
        C::PinMessage { channel, message } => changes::pin(true, *channel, *message),
        C::UnpinMessage { channel, message } => changes::pin(false, *channel, *message),
        C::FetchPins { channel } => changes::pins_asked(*channel),
        C::SetSaved(change) => keeping::set_saved(change),
        C::FetchSaved(query) => keeping::saved_asked(query),
        C::ScheduleMessage {
            channel,
            text,
            formatted,
            send_at_ms,
        } => keeping::schedule(*channel, text, formatted.as_ref(), *send_at_ms),
        C::RescheduleMessage { id, send_at_ms } => keeping::reschedule(*id, *send_at_ms),
        C::CancelScheduledMessage { id } => keeping::cancel(*id),
        C::FetchScheduled => keeping::scheduled_asked(),
        C::UpdateDraft(change) => keeping::update_draft(change),
        C::FetchDrafts => keeping::drafts_asked(),
        C::FetchDraft { channel, after_seq } => keeping::draft_asked(*channel, *after_seq),
        C::FetchHeldMessages(query) => moderation::held_asked(query),
        C::ReviewHeldMessage {
            id,
            approve,
            reason,
        } => moderation::review(*id, *approve, reason),
        C::StartTyping { channel } => moderation::start_typing(*channel),
        C::FetchWorkspaceStats { workspace } => moderation::stats_asked(*workspace),
        C::SearchMessages(query) => moderation::search_asked(query),
    }
}

pub(super) fn reply(command: &MessagingCommand, any: &Any) -> Result<MessagingReply, Fault> {
    use MessagingCommand as C;
    match command {
        C::SubscribeChannels { .. } => {
            let done: messaging::Subscribed = decode(any, messaging::SUBSCRIBED_TYPE)?;
            Ok(MessagingReply::Subscribed {
                channels: all(done.channel_ids, |b| id(&b))?,
                refused: all(done.refused, |b| id(&b))?,
            })
        }
        C::SendMessage { channel, .. } => messages::sent(*channel, any),
        C::FetchHistory { .. } => messages::history(any),
        C::FetchChannelDeltas { .. } => messages::deltas(any),
        C::EditMessage { .. } => changes::edited(any),
        C::DeleteMessage { .. } => changes::deleted(any),
        C::FetchRevisions(_) => changes::revisions(any),
        C::AddReaction { .. } | C::RemoveReaction { .. } => changes::reacted(any),
        C::FetchReactions(_) => changes::reactors(any),
        C::PinMessage { .. } | C::UnpinMessage { .. } => changes::pinned(any),
        C::FetchPins { .. } => changes::pin_list(any),
        C::SetSaved(_) => keeping::saved_update(any),
        C::FetchSaved(_) => keeping::saved_page(any),
        C::ScheduleMessage { .. }
        | C::RescheduleMessage { .. }
        | C::CancelScheduledMessage { .. } => keeping::one_scheduled(any),
        C::FetchScheduled => keeping::scheduled_list(any),
        C::UpdateDraft(_) => keeping::draft_saved(any),
        C::FetchDrafts => keeping::draft_heads(any),
        C::FetchDraft { .. } => keeping::draft(any),
        C::FetchHeldMessages(_) => moderation::held_page(any),
        C::ReviewHeldMessage { .. } => moderation::reviewed(any),
        // An empty yes (`google.protobuf.Empty`, not a contract message):
        // any yes will do, as for a ping.
        C::StartTyping { .. } => Ok(MessagingReply::Typed),
        C::FetchWorkspaceStats { .. } => moderation::numbers(any),
        C::SearchMessages(_) => moderation::matches(any),
    }
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        messaging::MESSAGE_POSTED => match messaging::MessagePosted::decode(payload) {
            Ok(p) => {
                let quoted = p
                    .quoted
                    .map(messages::chat_message)
                    .transpose()?
                    .flatten()
                    .map(Box::new);
                p.message
                    .map(messages::chat_message)
                    .transpose()?
                    .flatten()
                    .map(|m| Push::MessagePosted(Box::new(m), quoted))
            }
            Err(_) => None,
        },
        messaging::CHANNEL_HEAD_ADVANCED => messaging::ChannelHeadAdvanced::decode(payload)
            .ok()
            .map(messages::channel_head)
            .transpose()?
            .map(Push::ChannelHeadAdvanced),
        threads::THREAD_STARTED => threads::ThreadStarted::decode(payload)
            .ok()
            .map(|t| messages::thread_start(&t))
            .transpose()?
            .map(Push::ThreadStarted),
        threads::THREAD_UPDATED => threads::ThreadUpdated::decode(payload)
            .ok()
            .and_then(|u| u.summary)
            .map(messages::thread_summary)
            .transpose()?
            .map(Push::ThreadUpdated),
        link_cards::LINK_CARDS_UPDATED => link_cards::LinkCardsUpdated::decode(payload)
            .ok()
            .map(messages::cards)
            .transpose()?
            .map(Push::LinkCardsUpdated),
        edits::MESSAGE_EDITED
        | edits::MESSAGE_DELETED
        | reactions::REACTION_ADDED
        | reactions::REACTION_REMOVED
        | pins::MESSAGE_PINNED
        | pins::MESSAGE_UNPINNED => changes::push(kind, payload)?,
        saved::SAVED_UPDATED | scheduled::SCHEDULED_UPDATED | drafts::DRAFT_UPDATED => {
            keeping::push(kind, payload)?
        }
        held::HELD_MESSAGE_UPDATED | typing::TYPING_STARTED => moderation::push(kind, payload)?,
        _ => None,
    })
}
