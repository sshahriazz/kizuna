//! Held messages (slice 10.4), a workspace's numbers (4.6), typing (8.2)
//! and search (12.2) on the wire.

use std::time::Duration;

use kizuna_client_core::backend::{
    ChannelId, HeldId, HeldMessage, HeldPage, HeldQuery, HeldStatus, IdError, MessageHit,
    MessageMatches, MessagingReply, Push, SearchQuery, Typing, WorkspaceId, WorkspaceStats,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_messaging::{self as messaging, held, search, stats, typing};

use super::super::ids::{all, id, maybe_id, optional_id};
use super::super::{Fault, Request, decode};
use super::messages::chat_message;

pub(super) fn held_asked(query: &HeldQuery) -> Request {
    Request::new(
        held::FETCH_HELD_MESSAGES,
        &held::FetchHeldMessages {
            workspace_id: query.workspace.to_wire(),
            after_id: optional_id(query.after),
            limit: query.limit,
        },
    )
}

pub(super) fn review(id: HeldId, approve: bool, reason: &str) -> Request {
    Request::new(
        held::REVIEW_HELD_MESSAGE,
        &held::ReviewHeldMessage {
            id: id.to_wire(),
            approve,
            reason: reason.to_owned(),
        },
    )
}

pub(super) fn stats_asked(workspace: WorkspaceId) -> Request {
    Request::new(
        stats::FETCH_WORKSPACE_STATS,
        &messaging::FetchWorkspaceStats {
            workspace_id: workspace.to_wire(),
        },
    )
}

pub(super) fn start_typing(channel: ChannelId) -> Request {
    Request::new(
        typing::START_TYPING,
        &typing::StartTyping {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn search_asked(query: &SearchQuery) -> Request {
    Request::new(
        search::SEARCH_MESSAGES,
        &search::SearchMessages {
            query: query.query.clone(),
            workspace_id: optional_id(query.workspace),
            limit: query.limit,
            cursor: query.cursor.clone(),
        },
    )
}

pub(super) fn held_page(any: &Any) -> Result<MessagingReply, Fault> {
    let page: held::HeldMessages = decode(any, held::HELD_MESSAGES_TYPE)?;
    Ok(MessagingReply::HeldPage(HeldPage {
        held: all(page.held, held_message)?,
        more: page.more,
        total: page.total,
    }))
}

pub(super) fn reviewed(any: &Any) -> Result<MessagingReply, Fault> {
    let h: held::HeldMessage = decode(any, held::HELD_MESSAGE_TYPE)?;
    Ok(MessagingReply::Held(Box::new(held_message(h)?)))
}

pub(super) fn numbers(any: &Any) -> Result<MessagingReply, Fault> {
    let s: messaging::WorkspaceStats = decode(any, stats::WORKSPACE_STATS_TYPE)?;
    Ok(MessagingReply::WorkspaceStats(WorkspaceStats {
        workspace: id(&s.workspace_id)?,
        messages_this_week: s.messages_this_week,
        channel_count: s.channel_count,
        member_count: s.member_count,
        as_of_ms: s.as_of_ms,
    }))
}

pub(super) fn matches(any: &Any) -> Result<MessagingReply, Fault> {
    let m: search::MessageMatches = decode(any, search::MESSAGE_MATCHES_TYPE)?;
    let hits = all(m.hits, |h| {
        let Some(message) = h.message.map(chat_message).transpose()?.flatten() else {
            return Ok(None);
        };
        let channel = maybe_id(&h.channel_id)?.unwrap_or(message.channel_id);
        Ok(Some(MessageHit {
            message,
            snippet: h.snippet,
            highlights: h.highlights.iter().map(|r| (r.start, r.end)).collect(),
            channel,
        }))
    })?;
    Ok(MessagingReply::Matches(MessageMatches {
        hits: hits.into_iter().flatten().collect(),
        next_cursor: Some(m.next_cursor).filter(|c| !c.is_empty()),
    }))
}

/// The pushes of 10.4 and 8.2.
pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        held::HELD_MESSAGE_UPDATED => held::HeldMessage::decode(payload)
            .ok()
            .map(held_message)
            .transpose()?
            .map(|h| Push::HeldMessageUpdated(Box::new(h))),
        typing::TYPING_STARTED => match typing::TypingStarted::decode(payload) {
            Ok(t) => Some(Push::TypingStarted(Typing {
                channel: id(&t.channel_id)?,
                person: id(&t.principal_id)?,
                expires_in: Duration::from_millis(u64::from(t.expires_in_ms)),
            })),
            Err(_) => None,
        },
        _ => None,
    })
}

fn held_message(h: held::HeldMessage) -> Result<HeldMessage, IdError> {
    let status = match h.status() {
        held::HeldStatus::Approved => HeldStatus::Approved,
        held::HeldStatus::Rejected => HeldStatus::Rejected,
        held::HeldStatus::Pending | held::HeldStatus::Unspecified => HeldStatus::Pending,
    };
    Ok(HeldMessage {
        id: id(&h.id)?,
        workspace: id(&h.workspace_id)?,
        channel: id(&h.channel_id)?,
        author: id(&h.author_id)?,
        text: h.body.map(|b| b.text),
        reply_to: maybe_id(&h.reply_to_id)?,
        matched: h.matched,
        status,
        held_at_ms: h.held_at_ms,
        decided_by: maybe_id(&h.decided_by)?,
        decided_at_ms: (h.decided_at_ms != 0).then_some(h.decided_at_ms),
        reason: h.reason,
        message: maybe_id(&h.message_id)?,
    })
}
