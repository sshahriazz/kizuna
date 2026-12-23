//! Messages themselves on the wire: a message as the app keeps it (6.1,
//! with its reply, mentions, reactions, edit, thread, pin, cards and
//! files: 7.x, 9.3, 11.1 to 11.3; on your own, your send's key: O7), a
//! channel's head,
//! a thread's summary, sending (with a reply, a thread's copy, a forum
//! post or files), history pages (6.2) and resync's deltas (2.4).

use kizuna_client_core::backend::media::{FilePreview, FileState, MediaFile};
use kizuna_client_core::backend::{
    ChannelCursor, ChannelDelta, ChannelDeltas, ChannelHead, ChannelId, ChannelSaved, ChatMessage,
    Formatted, History, HistoryAnchor, IdError, IdempotencyKey, LinkCard, LinkCards, Mentions,
    MessageKind, MessagingReply, ReactionCount, SendOptions, ThreadStart, ThreadSummary,
};
use kizuna_contract_envelope::Any;
use kizuna_contract_messaging::{self as messaging, link_cards, threads};

use super::super::ids::{all, id, ids, maybe_id, optional_id, to_wire};
use super::super::{Fault, Request, decode};

pub(super) fn send(channel: ChannelId, text: &str, options: &SendOptions) -> Request {
    Request::new(
        messaging::SEND_MESSAGE,
        &messaging::SendMessage {
            channel_id: channel.to_wire(),
            body: Some(body(text, options.formatted.as_ref())),
            reply_to_id: optional_id(options.reply_to),
            // Files uploaded in the channel (11.1, F-C24).
            attachment_ids: to_wire(&options.files),
            also_to_channel: options.also_to_channel,
            new_post: options.new_post.as_ref().map(|p| messaging::NewForumPost {
                title: p.title.clone(),
                tag_ids: to_wire(&p.tags),
            }),
        },
    )
}

/// Words as a body: `text`, and `formatted`'s blocks if it is formatted
/// (F-C31; the engine checked it, and sends a plain one as plain text).
/// Reading them is `rich`'s.
pub(super) fn body(text: &str, formatted: Option<&Formatted>) -> messaging::Body {
    messaging::Body {
        text: text.to_owned(),
        rich: formatted.map(Formatted::rich),
    }
}

/// The answer to a send to `asked`: posted (in `asked`, or the new post
/// the server names), or held for review.
pub(super) fn sent(asked: ChannelId, any: &Any) -> Result<MessagingReply, Fault> {
    let sent: messaging::MessageSent = decode(any, messaging::MESSAGE_SENT_TYPE)?;
    if sent.held {
        return Ok(MessagingReply::MessageHeld {
            id: id(&sent.id)?,
            created_at_ms: sent.created_at_ms,
        });
    }
    Ok(MessagingReply::MessageSent {
        id: id(&sent.id)?,
        seq: sent.seq,
        created_at_ms: sent.created_at_ms,
        channel: maybe_id(&sent.channel_id)?.unwrap_or(asked),
        next_post_at_ms: (sent.next_post_at_ms != 0).then_some(sent.next_post_at_ms),
    })
}

pub(super) fn history_anchor(anchor: &HistoryAnchor) -> messaging::fetch_history::Anchor {
    use messaging::fetch_history::Anchor;
    match anchor {
        HistoryAnchor::Latest => Anchor::Latest(messaging::Latest {}),
        HistoryAnchor::Before(seq) => Anchor::BeforeSeq(*seq),
        HistoryAnchor::After(seq) => Anchor::AfterSeq(*seq),
        HistoryAnchor::AroundSeq(seq) => Anchor::AroundSeq(*seq),
        HistoryAnchor::AroundId(id) => Anchor::AroundId(id.to_wire()),
    }
}

pub(super) fn history(any: &Any) -> Result<MessagingReply, Fault> {
    let page: messaging::History = decode(any, messaging::HISTORY_TYPE)?;
    Ok(MessagingReply::History(History {
        messages: chat_messages(page.messages)?,
        more_before: page.more_before,
        more_after: page.more_after,
        last_seq: page.last_seq,
        quoted: chat_messages(page.quoted)?,
        threads: all(page.threads, thread_summary)?,
        saved: all(page.saved, super::keeping::saved_item)?,
        followed: ids(&page.followed)?,
    }))
}

pub(super) fn deltas_asked(cursors: &[ChannelCursor]) -> Request {
    Request::new(
        messaging::FETCH_CHANNEL_DELTAS,
        &messaging::FetchChannelDeltas {
            cursors: cursors
                .iter()
                .map(|c| messaging::ChannelCursor {
                    channel_id: c.channel.to_wire(),
                    last_seq: c.last_seq,
                    open: c.open,
                })
                .collect(),
        },
    )
}

pub(super) fn deltas(any: &Any) -> Result<MessagingReply, Fault> {
    let d: messaging::ChannelDeltas = decode(any, messaging::CHANNEL_DELTAS_TYPE)?;
    let channels = all(d.channels, delta)?.into_iter().flatten().collect();
    Ok(MessagingReply::Deltas(ChannelDeltas {
        channels,
        refused: ids(&d.refused)?,
        saved: all(d.saved, channel_saved)?,
    }))
}

/// Every saved item of the person's in one channel (G37).
fn channel_saved(c: messaging::ChannelSaved) -> Result<ChannelSaved, IdError> {
    Ok(ChannelSaved {
        channel: id(&c.channel_id)?,
        items: all(c.items, super::keeping::saved_item)?,
    })
}

/// One channel's delta; `None` without its head (nothing to place it by).
fn delta(d: messaging::ChannelDelta) -> Result<Option<ChannelDelta>, IdError> {
    let Some(head) = d.head else {
        return Ok(None);
    };
    Ok(Some(ChannelDelta {
        head: channel_head(head)?,
        messages: chat_messages(d.messages)?,
        reload: d.reload,
        quoted: chat_messages(d.quoted)?,
        updated: chat_messages(d.updated)?,
        threads: all(d.threads, thread_summary)?,
        saved: all(d.saved, super::keeping::saved_item)?,
        followed: ids(&d.followed)?,
    }))
}

/// A message as the app keeps it; `None` for one this build doesn't know
/// how to show (a kind or system event from a newer server, or one without
/// its body). A bad id is an error.
pub(super) fn chat_message(m: messaging::ChatMessage) -> Result<Option<ChatMessage>, IdError> {
    let (channel_id, message_id, author_id) = (id(&m.channel_id)?, id(&m.id)?, id(&m.author_id)?);
    let kind = match m.kind() {
        _ if m.unreadable => MessageKind::Unreadable,
        _ if m.deleted => MessageKind::Deleted,
        messaging::MessageKind::Default | messaging::MessageKind::Reply => match &m.body {
            Some(body) => MessageKind::Text(super::rich::body(body)),
            None => return Ok(None),
        },
        messaging::MessageKind::System => match m.system.as_ref().and_then(|s| s.event.as_ref()) {
            Some(messaging::system_event::Event::Joined(_)) => MessageKind::Joined,
            Some(messaging::system_event::Event::Pinned(p)) => MessageKind::Pinned {
                message: id(&p.message_id)?,
            },
            None => return Ok(None),
        },
        messaging::MessageKind::Unspecified => return Ok(None),
    };
    let mut message = ChatMessage::new(
        channel_id,
        message_id,
        m.seq,
        author_id,
        kind,
        m.created_at_ms,
    );
    message.reply_to = maybe_id(&m.reply_to_id)?;
    message.mentions = Mentions {
        people: ids(&m.mention_user_ids)?,
        roles: ids(&m.mention_role_ids)?,
        everyone: m.mention_everyone,
        here: m.mention_here,
    };
    message.reactions = m
        .reactions
        .into_iter()
        .map(|r| ReactionCount {
            emoji: r.emoji,
            count: r.count,
            me: r.me,
        })
        .collect();
    message.edited_at_ms = (m.edited_at_ms != 0).then_some(m.edited_at_ms);
    message.thread = maybe_id(&m.thread_id)?;
    message.from_thread = maybe_id(&m.sent_from_thread_id)?;
    message.pinned = m.pinned;
    message.link_cards = m.link_cards.into_iter().map(link_card).collect();
    // Its files (11.1), sent in its channel and so ready there.
    // One file not understood goes; the message and its other files stay.
    message.attachments = m
        .attachments
        .into_iter()
        .filter_map(|a| attachment(channel_id, a))
        .collect();
    // On your own copies only (O7); one of another length is no key.
    message.send_key = <[u8; 16]>::try_from(m.idempotency_key.as_slice())
        .ok()
        .map(IdempotencyKey);
    Ok(Some(message))
}

/// The messages of a page this build can show, or the first bad id.
pub(super) fn chat_messages(
    list: Vec<messaging::ChatMessage>,
) -> Result<Vec<ChatMessage>, IdError> {
    Ok(all(list, chat_message)?.into_iter().flatten().collect())
}

/// A channel head as the app keeps it.
pub(super) fn channel_head(h: messaging::ChannelHeadAdvanced) -> Result<ChannelHead, IdError> {
    Ok(ChannelHead {
        workspace_id: maybe_id(&h.workspace_id)?,
        channel_id: id(&h.channel_id)?,
        last_seq: h.last_seq,
        last_message_seq: h.last_message_seq,
        last_message_id: maybe_id(&h.last_message_id)?,
        last_message_at_ms: h.last_message_at_ms,
        pin_count: h.pin_count,
    })
}

/// A thread's summary as the message list shows it.
pub(super) fn thread_summary(s: threads::ThreadSummary) -> Result<ThreadSummary, IdError> {
    Ok(ThreadSummary {
        thread: id(&s.thread_id)?,
        channel: id(&s.channel_id)?,
        root: id(&s.root_message_id)?,
        reply_count: s.reply_count,
        last_reply_at_ms: s.last_reply_at_ms,
        recent_authors: ids(&s.recent_author_ids)?,
        last_message_seq: s.last_message_seq,
    })
}

pub(super) fn thread_start(t: &threads::ThreadStarted) -> Result<ThreadStart, IdError> {
    Ok(ThreadStart {
        channel: id(&t.channel_id)?,
        message: id(&t.message_id)?,
        thread: id(&t.thread_id)?,
        seq: t.seq,
    })
}

/// A file on a message in `channel` (11.1), as the app keeps any file:
/// ready (only a ready file is sent), with its preview if it has one
/// (11.2). `None` for a file whose id isn't one (it is left out); a
/// preview whose id isn't one is left out, the file kept.
fn attachment(channel: ChannelId, a: messaging::Attachment) -> Option<MediaFile> {
    let preview = a.preview.and_then(|p| {
        Some(FilePreview {
            id: id(&p.id).ok()?,
            content_type: p.content_type,
            width: p.width,
            height: p.height,
        })
    });
    Some(MediaFile {
        id: id(&a.id).ok()?,
        channel: Some(channel),
        state: FileState::Ready,
        filename: a.filename,
        content_type: a.content_type,
        size_bytes: a.size_bytes,
        width: a.width,
        height: a.height,
        duration_ms: a.duration_ms,
        blurhash: a.blurhash,
        preview,
        preview_of: None,
        picture: None,
    })
}

fn link_card(c: link_cards::LinkCard) -> LinkCard {
    LinkCard {
        url: c.url,
        site: c.site,
        title: c.title,
        description: c.description,
    }
}

pub(super) fn cards(c: link_cards::LinkCardsUpdated) -> Result<LinkCards, IdError> {
    Ok(LinkCards {
        channel: id(&c.channel_id)?,
        message: id(&c.message_id)?,
        seq: c.seq,
        cards: c.cards.into_iter().map(link_card).collect(),
    })
}
