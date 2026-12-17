//! Changes to messages already sent on the wire: edits, deletes and their
//! earlier words (slice 7.1), reactions and who reacted (7.3), pins (7.5).

use kizuna_client_core::backend::{
    ChannelId, Formatted, IdError, MessageGone, MessageId, MessageRevision, MessagingReply, Pin,
    PinChange, Push, ReactionChange, Reactors, ReactorsQuery, Revisions, RevisionsQuery,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_messaging::{self as messaging, edits, pins, reactions};

use super::super::ids::{all, id, ids, maybe_id, optional_id};
use super::super::{Fault, Request, decode};
use super::messages::{body, chat_message};

pub(super) fn edit(
    channel: ChannelId,
    message: MessageId,
    text: &str,
    formatted: Option<&Formatted>,
) -> Request {
    Request::new(
        edits::EDIT_MESSAGE,
        &messaging::EditMessage {
            channel_id: channel.to_wire(),
            message_id: message.to_wire(),
            body: Some(body(text, formatted)),
        },
    )
}

pub(super) fn delete(channel: ChannelId, message: MessageId) -> Request {
    Request::new(
        edits::DELETE_MESSAGE,
        &messaging::DeleteMessage {
            channel_id: channel.to_wire(),
            message_id: message.to_wire(),
        },
    )
}

pub(super) fn revisions_asked(query: &RevisionsQuery) -> Request {
    Request::new(
        edits::FETCH_REVISIONS,
        &messaging::FetchRevisions {
            channel_id: query.channel.to_wire(),
            message_id: query.message.to_wire(),
            before_revision: query.before.unwrap_or(0),
            limit: query.limit,
        },
    )
}

/// Add (`add`) or take back a reaction.
pub(super) fn react(add: bool, channel: ChannelId, message: MessageId, emoji: &str) -> Request {
    let (channel_id, message_id, emoji) = (channel.to_wire(), message.to_wire(), emoji.to_owned());
    if add {
        Request::new(
            reactions::ADD_REACTION,
            &messaging::AddReaction {
                channel_id,
                message_id,
                emoji,
            },
        )
    } else {
        Request::new(
            reactions::REMOVE_REACTION,
            &messaging::RemoveReaction {
                channel_id,
                message_id,
                emoji,
            },
        )
    }
}

pub(super) fn reactors_asked(query: &ReactorsQuery) -> Request {
    Request::new(
        reactions::FETCH_REACTIONS,
        &messaging::FetchReactions {
            channel_id: query.channel.to_wire(),
            message_id: query.message.to_wire(),
            emoji: query.emoji.clone(),
            after_principal_id: optional_id(query.after),
            limit: query.limit,
        },
    )
}

/// Pin (`pin`) or unpin a message.
pub(super) fn pin(pin: bool, channel: ChannelId, message: MessageId) -> Request {
    let (channel_id, message_id) = (channel.to_wire(), message.to_wire());
    if pin {
        Request::new(
            pins::PIN_MESSAGE,
            &pins::PinMessage {
                channel_id,
                message_id,
            },
        )
    } else {
        Request::new(
            pins::UNPIN_MESSAGE,
            &pins::UnpinMessage {
                channel_id,
                message_id,
            },
        )
    }
}

pub(super) fn pins_asked(channel: ChannelId) -> Request {
    Request::new(
        pins::FETCH_PINS,
        &pins::FetchPins {
            channel_id: channel.to_wire(),
        },
    )
}

pub(super) fn edited(any: &Any) -> Result<MessagingReply, Fault> {
    let e: messaging::Edited = decode(any, edits::EDITED_TYPE)?;
    Ok(MessagingReply::Edited {
        changed: e.changed,
        seq: e.seq,
        edited_at_ms: e.edited_at_ms,
    })
}

pub(super) fn deleted(any: &Any) -> Result<MessagingReply, Fault> {
    let d: messaging::Deleted = decode(any, edits::DELETED_TYPE)?;
    Ok(MessagingReply::Deleted {
        changed: d.changed,
        seq: d.seq,
    })
}

pub(super) fn revisions(any: &Any) -> Result<MessagingReply, Fault> {
    let page: messaging::Revisions = decode(any, edits::REVISIONS_TYPE)?;
    Ok(MessagingReply::Revisions(Revisions {
        revisions: page
            .revisions
            .into_iter()
            .map(|r| MessageRevision {
                revision: r.revision,
                text: r.body.filter(|_| !r.unreadable).map(|b| b.text),
                replaced_at_ms: r.replaced_at_ms,
            })
            .collect(),
        more: page.more,
    }))
}

pub(super) fn reacted(any: &Any) -> Result<MessagingReply, Fault> {
    let r: messaging::Reacted = decode(any, reactions::REACTED_TYPE)?;
    Ok(MessagingReply::Reacted {
        changed: r.changed,
        seq: r.seq,
        count: r.count,
    })
}

pub(super) fn reactors(any: &Any) -> Result<MessagingReply, Fault> {
    let r: messaging::Reactors = decode(any, reactions::REACTORS_TYPE)?;
    Ok(MessagingReply::Reactors(Reactors {
        people: ids(&r.principal_ids)?,
        more: r.more,
    }))
}

pub(super) fn pinned(any: &Any) -> Result<MessagingReply, Fault> {
    let p: pins::Pinned = decode(any, pins::PINNED_TYPE)?;
    Ok(MessagingReply::Pinned {
        changed: p.changed,
        seq: p.seq,
        pin_count: p.pin_count,
    })
}

pub(super) fn pin_list(any: &Any) -> Result<MessagingReply, Fault> {
    let list: pins::Pins = decode(any, pins::PINS_TYPE)?;
    let pins = all(list.pins, |p| {
        let Some(message) = p.message.map(chat_message).transpose()?.flatten() else {
            return Ok(None);
        };
        Ok(Some(Pin {
            message,
            pinned_by: maybe_id(&p.pinned_by)?,
            pinned_at_ms: p.pinned_at_ms,
        }))
    })?;
    Ok(MessagingReply::Pins(pins.into_iter().flatten().collect()))
}

/// The pushes of 7.1, 7.3 and 7.5.
pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        edits::MESSAGE_EDITED => messaging::MessageEdited::decode(payload)
            .ok()
            .and_then(|e| e.message)
            .map(chat_message)
            .transpose()?
            .flatten()
            .map(|m| Push::MessageEdited(Box::new(m))),
        edits::MESSAGE_DELETED => match messaging::MessageDeleted::decode(payload) {
            Ok(d) => Some(Push::MessageDeleted(MessageGone {
                channel: id(&d.channel_id)?,
                message: id(&d.message_id)?,
            })),
            Err(_) => None,
        },
        reactions::REACTION_ADDED | reactions::REACTION_REMOVED => {
            match messaging::ReactionChanged::decode(payload) {
                Ok(r) => {
                    let change = ReactionChange {
                        channel: id(&r.channel_id)?,
                        message: id(&r.message_id)?,
                        emoji: r.emoji,
                        person: id(&r.principal_id)?,
                        count: r.count,
                    };
                    Some(if kind == reactions::REACTION_ADDED {
                        Push::ReactionAdded(change)
                    } else {
                        Push::ReactionRemoved(change)
                    })
                }
                Err(_) => None,
            }
        }
        pins::MESSAGE_PINNED | pins::MESSAGE_UNPINNED => match pins::PinChanged::decode(payload) {
            Ok(p) => {
                let change = PinChange {
                    channel: id(&p.channel_id)?,
                    message: id(&p.message_id)?,
                    person: id(&p.principal_id)?,
                    pin_count: p.pin_count,
                    seq: p.seq,
                };
                Some(if kind == pins::MESSAGE_PINNED {
                    Push::MessagePinned(change)
                } else {
                    Push::MessageUnpinned(change)
                })
            }
            Err(_) => None,
        },
        _ => None,
    })
}
