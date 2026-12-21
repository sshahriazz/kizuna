//! The rows themselves, made from their sources (only for the rows in the
//! window), each with what screen readers hear for it (docs/04 §11.3:
//! author, time, content, edited, state, files, reactions, thread).

use std::sync::Arc;

use kizuna_client_core::backend::{ChatMessage, MessageKind};
use kizuna_client_store::{Delivery, Outgoing};

use super::attachments;
use super::context::Context;
use super::parts::{
    add_reaction, line_of, mentions_in, reactions, reply_quote, sentence, system, thread_line,
};
use super::spine::Slot;
use super::{
    AddReaction, ChannelRow, Content, DayRow, Edge, Edited, MessageRow, NewMessagesRow, RowKey,
    SendState, SystemRow, TimeLabel, TopRow, words,
};

/// `slot`'s row.
pub(super) fn row(slot: &Slot<'_>, cx: &Context<'_>) -> ChannelRow {
    match slot {
        Slot::Top(edge) => ChannelRow::Top(top(*edge, cx)),
        Slot::Day(day) => {
            let label = cx.calendar.words.day_label(*day, cx.today);
            ChannelRow::Day(DayRow {
                day: *day,
                a11y_label: label.clone(),
                label,
            })
        }
        Slot::NewMessages => ChannelRow::NewMessages(NewMessagesRow {
            label: words::NEW_MESSAGES.to_owned(),
            a11y_label: words::NEW_MESSAGES.to_owned(),
        }),
        Slot::Message { m, key, first } => message(m, *key, *first, cx),
        // Its last row is kept while it fades; this is only for one never
        // built (it fades from off screen).
        Slot::Leaving { m, key } => message(m, *key, true, cx),
        Slot::Local { o, first } => ChannelRow::Message(Arc::new(local(o, *first, cx))),
    }
}

/// The row above the oldest loaded message.
fn top(edge: Edge, cx: &Context<'_>) -> TopRow {
    let text = match edge {
        Edge::Loading => words::LOADING_OLDER.to_owned(),
        Edge::Failed => words::OLDER_FAILED.to_owned(),
        Edge::Start => words::start_of(cx.channel_name),
    };
    TopRow {
        edge,
        a11y_label: text.clone(),
        text,
        retry: edge == Edge::Failed,
    }
}

/// A time's words.
fn time(at_ms: i64, cx: &Context<'_>) -> TimeLabel {
    cx.calendar.time(at_ms, cx.today)
}

/// A message's row: a person's, a tombstone, or a system message's.
fn message(m: &ChatMessage, key: RowKey, first: bool, cx: &Context<'_>) -> ChannelRow {
    message_with(m, key, first, true, cx)
}

/// A message outside the list (a thread's root over its replies, 9.3):
/// the first of a group, without its thread line (the panel is the
/// thread).
pub(super) fn lone(m: &ChatMessage, cx: &Context<'_>) -> ChannelRow {
    message_with(m, RowKey::Message(m.id), true, false, cx)
}

/// [`message`], with its thread line or not.
fn message_with(
    m: &ChatMessage,
    key: RowKey,
    first: bool,
    with_thread: bool,
    cx: &Context<'_>,
) -> ChannelRow {
    let content = match &m.kind {
        MessageKind::Text(body) => Content::Form(body.shared_form()),
        MessageKind::Deleted => Content::Deleted,
        MessageKind::Unreadable => Content::Unreadable,
        MessageKind::Joined | MessageKind::Pinned { .. } => {
            let (event, parts) = system(m, cx);
            let time = time(m.created_at_ms, cx);
            let said = sentence(&parts);
            let a11y_label = format!("{}, {}", said.trim_end_matches('.'), time.label);
            return ChannelRow::System(Arc::new(SystemRow {
                key,
                id: m.id,
                event,
                parts,
                time,
                a11y_label,
            }));
        }
    };
    let spoken = match &m.kind {
        MessageKind::Text(body) => line_of(body.form(), cx, words::SPOKEN_MAX),
        _ => content.words().unwrap_or_default().to_owned(),
    };
    let mentions = match &m.kind {
        MessageKind::Text(body) => mentions_in(body.form(), cx),
        _ => Vec::new(),
    };
    let edited = m.edited_at_ms.map(|at| Edited {
        label: words::EDITED.to_owned(),
        full: cx.calendar.words.full(cx.calendar.zone.local(at)),
    });
    let mut row = MessageRow {
        key,
        id: Some(m.id),
        local: None,
        author: cx.face(m.author_id),
        first_in_group: first,
        time: time(m.created_at_ms, cx),
        content,
        mentions,
        edited,
        reply: m.reply_to.map(|to| reply_quote(to, cx)),
        link_cards: m.link_cards.clone(),
        attachments: attachments::views(&m.attachments, cx.files),
        reactions: reactions(&m.reactions, cx),
        thread: if with_thread {
            thread_line(m.id, cx)
        } else {
            None
        },
        from_thread: m.from_thread,
        state: if cx.me == Some(m.author_id) {
            SendState::Sent
        } else {
            SendState::Posted
        },
        pinned: m.pinned,
        saved: cx.saved(m.id),
        react: add_reaction(m.reactions.len(), cx),
        post: cx.may_post,
        mentions_you: cx.mentions_you(m),
        actions: matches!(m.kind, MessageKind::Text(_)),
        a11y_label: String::new(),
    };
    row.a11y_label = label(&row, &spoken);
    ChannelRow::Message(Arc::new(row))
}

/// A message of yours on its way (or failed): as written, formatted and
/// with its mentions as a sent one's (the form built when it was written,
/// F-C31), with where it is (§9.6's pending, failed and queued rows).
fn local(o: &Outgoing, first: bool, cx: &Context<'_>) -> MessageRow {
    let state = match &o.delivery {
        Delivery::Sending => SendState::Sending,
        Delivery::Queued => SendState::Queued,
        Delivery::Failed(why) => SendState::Failed {
            why: why.message().to_owned(),
        },
        Delivery::Held(_) => SendState::Held,
        Delivery::Rejected(why) => SendState::Rejected { why: why.clone() },
    };
    let spoken = line_of(o.body.form(), cx, words::SPOKEN_MAX);
    let mut row = MessageRow {
        key: RowKey::Local(o.local_id),
        id: None,
        local: Some(o.local_id),
        author: cx.face(o.author),
        first_in_group: first,
        time: time(o.written_at_ms, cx),
        content: Content::Form(o.body.shared_form()),
        mentions: mentions_in(o.body.form(), cx),
        edited: None,
        reply: o.options.reply_to.map(|to| reply_quote(to, cx)),
        link_cards: Vec::new(),
        // Your files as sent from here (those this run remembers).
        attachments: attachments::views(&local_files(o, cx), cx.files),
        reactions: None,
        thread: None,
        from_thread: None,
        state,
        pinned: false,
        saved: false,
        react: AddReaction::NotAllowed,
        post: false,
        mentions_you: false,
        actions: false,
        a11y_label: String::new(),
    };
    row.a11y_label = label(&row, &spoken);
    row
}

/// The files of your message `o` on its way: those this run sent from
/// here, in order (a send kept from an earlier run shows its files once
/// the server has it).
pub(super) fn local_files(
    o: &Outgoing,
    cx: &Context<'_>,
) -> Vec<kizuna_client_core::backend::MediaFile> {
    o.options
        .files
        .iter()
        .filter_map(|f| cx.files.uploads.sent_file(*f))
        .map(|s| s.file.clone())
        .collect()
}

/// What screen readers hear for a message row (§11.3), each item whole on
/// its own, a continuation's author too: "Mei Chen, 10:42, replying to
/// Aiko: the deploy is green, Looks good, edited, 2 reactions: 🎉 3, you
/// reacted; 👀 1, 3 replies, last reply 2 hours ago".
fn label(row: &MessageRow, spoken: &str) -> String {
    let mut parts: Vec<&str> = vec![row.author.name.as_str(), row.time.label.as_str()];
    let reply = row
        .reply
        .as_ref()
        .map(|quote| lower_first(&quote.a11y_label));
    if let Some(reply) = &reply {
        parts.push(reply);
    }
    parts.push(spoken);
    if row.edited.is_some() {
        parts.push(words::EDITED_SPOKEN);
    }
    if row.pinned {
        parts.push(words::PINNED_SPOKEN);
    }
    if row.saved {
        parts.push(words::SAVED_SPOKEN);
    }
    if row.mentions_you {
        parts.push(words::MENTIONS_YOU);
    }
    if row.from_thread.is_some() {
        parts.push(words::FROM_A_THREAD);
    }
    let cards: Vec<String> = row
        .link_cards
        .iter()
        .map(|card| {
            let named = [&card.title, &card.site, &card.url]
                .into_iter()
                .find(|s| !s.trim().is_empty())
                .map_or("", |s| s.as_str());
            words::link_preview(named)
        })
        .collect();
    parts.extend(cards.iter().map(String::as_str));
    let files = attachments::spoken(&row.attachments);
    parts.push(&files);
    if let Some(state) = row.state.spoken() {
        parts.push(state);
    }
    if let Some(reactions) = &row.reactions {
        parts.push(&reactions.summary);
    }
    if let Some(thread) = &row.thread {
        parts.push(&thread.a11y_label);
    }
    parts.retain(|p| !p.is_empty());
    parts.join(", ")
}

/// "Replying to …" mid-sentence: "replying to …".
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}
