//! What the person keeps on the wire: saved messages and their reminders,
//! scheduled messages (slice 7.5), and drafts (6.4).

use kizuna_client_core::backend::{
    ChannelId, Draft, DraftChange, DraftHead, DraftPushed, DraftUpdate, Formatted, IdError,
    MessagingReply, Push, SavedChange, SavedEntry, SavedItem, SavedPage, SavedQuery, SavedUpdate,
    ScheduledId, ScheduledMessage, ScheduledStatus,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_messaging::{self as messaging, drafts, saved, scheduled};

use super::super::ids::{all, id, maybe_id, optional_id};
use super::super::{Fault, Request, decode};
use super::messages::{body, chat_message};

pub(super) fn set_saved(change: &SavedChange) -> Request {
    Request::new(
        saved::SET_SAVED,
        &saved::SetSaved {
            channel_id: change.channel.to_wire(),
            message_id: change.message.to_wire(),
            saved: change.saved,
            remind_at_ms: change.remind_at_ms.unwrap_or(0),
            done: change.done,
        },
    )
}

pub(super) fn saved_asked(query: &SavedQuery) -> Request {
    let (before_saved_at_ms, before_message) = match query.before {
        Some((at, message)) => (at, Some(message)),
        None => (0, None),
    };
    Request::new(
        saved::FETCH_SAVED,
        &saved::FetchSaved {
            done: query.done,
            before_saved_at_ms,
            before_message_id: optional_id(before_message),
            limit: query.limit,
        },
    )
}

pub(super) fn schedule(
    channel: ChannelId,
    text: &str,
    formatted: Option<&Formatted>,
    send_at_ms: i64,
) -> Request {
    Request::new(
        scheduled::SCHEDULE_MESSAGE,
        &scheduled::ScheduleMessage {
            channel_id: channel.to_wire(),
            body: Some(body(text, formatted)),
            send_at_ms,
        },
    )
}

pub(super) fn reschedule(id: ScheduledId, send_at_ms: i64) -> Request {
    Request::new(
        scheduled::RESCHEDULE_MESSAGE,
        &scheduled::RescheduleMessage {
            id: id.to_wire(),
            send_at_ms,
        },
    )
}

pub(super) fn cancel(id: ScheduledId) -> Request {
    Request::new(
        scheduled::CANCEL_SCHEDULED_MESSAGE,
        &scheduled::CancelScheduledMessage { id: id.to_wire() },
    )
}

pub(super) fn scheduled_asked() -> Request {
    Request::new(scheduled::FETCH_SCHEDULED, &scheduled::FetchScheduled {})
}

pub(super) fn update_draft(change: &DraftChange) -> Request {
    Request::new(
        drafts::UPDATE_DRAFT,
        &messaging::UpdateDraft {
            channel_id: change.channel.to_wire(),
            update: change.update.clone(),
            replaces_seq: change.replaces_seq,
            clear: change.clear,
        },
    )
}

pub(super) fn drafts_asked() -> Request {
    Request::new(drafts::FETCH_DRAFTS, &messaging::FetchDrafts {})
}

pub(super) fn draft_asked(channel: ChannelId, after_seq: u64) -> Request {
    Request::new(
        drafts::FETCH_DRAFT,
        &messaging::FetchDraft {
            channel_id: channel.to_wire(),
            after_seq,
        },
    )
}

pub(super) fn saved_update(any: &Any) -> Result<MessagingReply, Fault> {
    let u: saved::SavedUpdated = decode(any, saved::SAVED_UPDATED_TYPE)?;
    updated(u)?
        .map(MessagingReply::Saved)
        .ok_or(Fault::NotUnderstood)
}

pub(super) fn saved_page(any: &Any) -> Result<MessagingReply, Fault> {
    let page: saved::SavedItems = decode(any, saved::SAVED_ITEMS_TYPE)?;
    let entries = all(page.entries, |e| {
        let Some(item) = e.item.map(saved_item).transpose()? else {
            return Ok(None);
        };
        let message = e.message.map(chat_message).transpose()?.flatten();
        Ok(Some(SavedEntry { item, message }))
    })?;
    Ok(MessagingReply::SavedPage(SavedPage {
        entries: entries.into_iter().flatten().collect(),
        more: page.more,
    }))
}

pub(super) fn one_scheduled(any: &Any) -> Result<MessagingReply, Fault> {
    let u: scheduled::ScheduledUpdated = decode(any, scheduled::SCHEDULED_UPDATED_TYPE)?;
    match u.scheduled.map(scheduled_message).transpose()? {
        Some(s) => Ok(MessagingReply::Scheduled(s)),
        None => Err(Fault::NotUnderstood),
    }
}

pub(super) fn scheduled_list(any: &Any) -> Result<MessagingReply, Fault> {
    let list: scheduled::ScheduledMessages = decode(any, scheduled::SCHEDULED_MESSAGES_TYPE)?;
    Ok(MessagingReply::ScheduledList(all(
        list.scheduled,
        scheduled_message,
    )?))
}

pub(super) fn draft_saved(any: &Any) -> Result<MessagingReply, Fault> {
    let saved: messaging::DraftSaved = decode(any, drafts::DRAFT_SAVED_TYPE)?;
    Ok(MessagingReply::DraftSaved {
        seq: saved.seq,
        compact: saved.compact,
    })
}

pub(super) fn draft_heads(any: &Any) -> Result<MessagingReply, Fault> {
    let list: messaging::Drafts = decode(any, drafts::DRAFTS_TYPE)?;
    Ok(MessagingReply::Drafts(all(list.drafts, draft_head)?))
}

pub(super) fn draft(any: &Any) -> Result<MessagingReply, Fault> {
    let d: messaging::Draft = decode(any, drafts::DRAFT_TYPE)?;
    Ok(MessagingReply::Draft(Draft {
        head: d.head.map(draft_head).transpose()?,
        updates: d
            .updates
            .into_iter()
            .map(|u| DraftUpdate {
                seq: u.seq,
                update: u.update,
            })
            .collect(),
    }))
}

/// The pushes of 7.5 and 6.4.
pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        saved::SAVED_UPDATED => match saved::SavedUpdated::decode(payload) {
            Ok(u) => updated(u)?.map(Push::SavedUpdated),
            Err(_) => None,
        },
        scheduled::SCHEDULED_UPDATED => scheduled::ScheduledUpdated::decode(payload)
            .ok()
            .and_then(|u| u.scheduled)
            .map(scheduled_message)
            .transpose()?
            .map(Push::ScheduledUpdated),
        drafts::DRAFT_UPDATED => match messaging::DraftUpdated::decode(payload) {
            Ok(d) => Some(Push::DraftUpdated(DraftPushed {
                channel: id(&d.channel_id)?,
                seq: d.seq,
                update: d.update,
                replaces_seq: d.replaces_seq,
                cleared: d.cleared,
            })),
            Err(_) => None,
        },
        _ => None,
    })
}

/// A saved item's change; `None` without the item.
fn updated(u: saved::SavedUpdated) -> Result<Option<SavedUpdate>, IdError> {
    let Some(item) = u.item.map(saved_item).transpose()? else {
        return Ok(None);
    };
    Ok(Some(SavedUpdate {
        item,
        removed: u.removed,
        reminder: u.reminder,
    }))
}

/// 0 on the wire: not set.
fn when(ms: i64) -> Option<i64> {
    (ms != 0).then_some(ms)
}

pub(super) fn saved_item(i: saved::SavedItem) -> Result<SavedItem, IdError> {
    Ok(SavedItem {
        channel: id(&i.channel_id)?,
        message: id(&i.message_id)?,
        remind_at_ms: when(i.remind_at_ms),
        reminded_at_ms: when(i.reminded_at_ms),
        done_at_ms: when(i.done_at_ms),
        saved_at_ms: i.saved_at_ms,
    })
}

fn scheduled_message(s: scheduled::ScheduledMessage) -> Result<ScheduledMessage, IdError> {
    let status = match s.status() {
        scheduled::ScheduledStatus::Sent => ScheduledStatus::Sent,
        scheduled::ScheduledStatus::Cancelled => ScheduledStatus::Cancelled,
        scheduled::ScheduledStatus::Failed => ScheduledStatus::Failed,
        // A status this build doesn't know shows as still waiting.
        scheduled::ScheduledStatus::Scheduled | scheduled::ScheduledStatus::Unspecified => {
            ScheduledStatus::Scheduled
        }
    };
    Ok(ScheduledMessage {
        id: id(&s.id)?,
        channel: id(&s.channel_id)?,
        text: s.body.map(|b| b.text),
        send_at_ms: s.send_at_ms,
        status,
        message: maybe_id(&s.message_id)?,
        failure: s.failure,
        created_at_ms: s.created_at_ms,
    })
}

fn draft_head(h: messaging::DraftHead) -> Result<DraftHead, IdError> {
    Ok(DraftHead {
        channel: id(&h.channel_id)?,
        workspace: maybe_id(&h.workspace_id)?,
        last_seq: h.last_seq,
        cleared_seq: h.cleared_seq,
        empty: h.empty,
        updated_at_ms: h.updated_at_ms,
    })
}
