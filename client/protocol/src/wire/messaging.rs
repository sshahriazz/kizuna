//! Messaging on the wire: subscribing and sending (slice 6.1), history
//! (6.2), and what's pushed to subscribers.

use kizuna_client_core::backend::{
    ChannelHead, ChatMessage, History, HistoryAnchor, IdError, MessageKind, MessagingCommand,
    MessagingReply, Push,
};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_messaging as messaging;

use super::ids::{all, id, maybe_id, to_wire};
use super::{Fault, Request, decode};

/// What the simulation's [`MessagingCommand::Post`] goes as: a type the
/// server has no command for yet, so it is refused there.
const POST: &str = "messaging.send";

pub(super) fn request(command: &MessagingCommand) -> Request {
    match command {
        MessagingCommand::Post { .. } => Request::bare(POST),
        MessagingCommand::SubscribeChannels { channels } => Request::new(
            messaging::SUBSCRIBE_CHANNELS,
            &messaging::SubscribeChannels {
                channel_ids: to_wire(channels),
            },
        ),
        MessagingCommand::SendMessage { channel, text } => Request::new(
            messaging::SEND_MESSAGE,
            &messaging::SendMessage {
                channel_id: channel.to_wire(),
                body: Some(messaging::Body {
                    text: text.clone(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: Vec::new(),
                also_to_channel: false,
                new_post: None,
            },
        ),
        MessagingCommand::FetchHistory {
            channel,
            anchor,
            limit,
        } => Request::new(
            messaging::FETCH_HISTORY,
            &messaging::FetchHistory {
                channel_id: channel.to_wire(),
                anchor: Some(history_anchor(anchor)),
                limit: *limit,
            },
        ),
    }
}

/// [`MessagingCommand::Post`] is the simulation's (the sample
/// workspaces' messages); the rest are the server's.
pub(super) fn on_server(command: &MessagingCommand) -> bool {
    match command {
        MessagingCommand::Post { .. } => false,
        MessagingCommand::SubscribeChannels { .. }
        | MessagingCommand::SendMessage { .. }
        | MessagingCommand::FetchHistory { .. } => true,
    }
}

pub(super) fn reply(command: &MessagingCommand, any: &Any) -> Result<MessagingReply, Fault> {
    Ok(match command {
        // Posting arrives with its slice (6.x); until then the server
        // never says yes.
        MessagingCommand::Post { .. } => return Err(Fault::NotUnderstood),
        MessagingCommand::SubscribeChannels { .. } => {
            let done: messaging::Subscribed = decode(any, messaging::SUBSCRIBED_TYPE)?;
            MessagingReply::Subscribed {
                channels: all(done.channel_ids, |b| id(&b))?,
                refused: all(done.refused, |b| id(&b))?,
            }
        }
        MessagingCommand::SendMessage { .. } => {
            let sent: messaging::MessageSent = decode(any, messaging::MESSAGE_SENT_TYPE)?;
            MessagingReply::MessageSent {
                id: id(&sent.id)?,
                seq: sent.seq,
                created_at_ms: sent.created_at_ms,
            }
        }
        MessagingCommand::FetchHistory { .. } => {
            let page: messaging::History = decode(any, messaging::HISTORY_TYPE)?;
            MessagingReply::History(History {
                messages: chat_messages(page.messages)?,
                more_before: page.more_before,
                more_after: page.more_after,
                last_seq: page.last_seq,
            })
        }
    })
}

pub(super) fn push(kind: &str, payload: &[u8]) -> Result<Option<Push>, IdError> {
    Ok(match kind {
        messaging::MESSAGE_POSTED => messaging::MessagePosted::decode(payload)
            .ok()
            .and_then(|p| p.message)
            .map(chat_message)
            .transpose()?
            .flatten()
            .map(Push::MessagePosted),
        messaging::CHANNEL_HEAD_ADVANCED => messaging::ChannelHeadAdvanced::decode(payload)
            .ok()
            .map(channel_head)
            .transpose()?
            .map(Push::ChannelHeadAdvanced),
        _ => None,
    })
}

fn history_anchor(anchor: &HistoryAnchor) -> messaging::fetch_history::Anchor {
    use messaging::fetch_history::Anchor;
    match anchor {
        HistoryAnchor::Latest => Anchor::Latest(messaging::Latest {}),
        HistoryAnchor::Before(seq) => Anchor::BeforeSeq(*seq),
        HistoryAnchor::After(seq) => Anchor::AfterSeq(*seq),
        HistoryAnchor::AroundSeq(seq) => Anchor::AroundSeq(*seq),
        HistoryAnchor::AroundId(id) => Anchor::AroundId(id.to_wire()),
    }
}

/// A message as the app keeps it; `None` for one this build doesn't know
/// how to show (a kind or system event from a newer server, or one without
/// its body). A bad id is an error.
fn chat_message(m: messaging::ChatMessage) -> Result<Option<ChatMessage>, IdError> {
    let (channel_id, message_id, author_id) = (id(&m.channel_id)?, id(&m.id)?, id(&m.author_id)?);
    let kind = match m.kind() {
        _ if m.unreadable => MessageKind::Unreadable,
        // A reply shows as its text until the client has the quote chip
        // (7.2's client side); nothing is dropped meanwhile.
        messaging::MessageKind::Default | messaging::MessageKind::Reply => match m.body {
            Some(body) => MessageKind::Text(body.text),
            None => return Ok(None),
        },
        messaging::MessageKind::System => match m.system.and_then(|s| s.event) {
            Some(messaging::system_event::Event::Joined(_)) => MessageKind::Joined,
            // "pinned a message" (7.5): shown once the client has pins.
            Some(messaging::system_event::Event::Pinned(_)) | None => return Ok(None),
        },
        messaging::MessageKind::Unspecified => return Ok(None),
    };
    Ok(Some(ChatMessage {
        channel_id,
        id: message_id,
        seq: m.seq,
        author_id,
        kind,
        created_at_ms: m.created_at_ms,
    }))
}

/// The messages of a page this build can show, or the first bad id.
fn chat_messages(list: Vec<messaging::ChatMessage>) -> Result<Vec<ChatMessage>, IdError> {
    Ok(all(list, chat_message)?.into_iter().flatten().collect())
}

/// A channel head as the app keeps it.
fn channel_head(h: messaging::ChannelHeadAdvanced) -> Result<ChannelHead, IdError> {
    Ok(ChannelHead {
        workspace_id: maybe_id(&h.workspace_id)?,
        channel_id: id(&h.channel_id)?,
        last_seq: h.last_seq,
        last_message_seq: h.last_message_seq,
        last_message_id: maybe_id(&h.last_message_id)?,
        last_message_at_ms: h.last_message_at_ms,
    })
}
