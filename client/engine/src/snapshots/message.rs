//! A channel's window as kept (O5): its newest page of messages, the
//! originals their replies quote and the threads under them, as a
//! [`History`] page the messages store takes back. Every message is the
//! page's channel's (the key names it), so it isn't written per message;
//! nor is a send's key (the outbox matches keys only on what arrives in
//! this run, O7). Which of its messages you saved (G37) are kept with it
//! while every one's mark is known, so a window opened from the store
//! shows its marks and never says "not saved" of one it didn't know.

use kizuna_client_core::backend::messages::HISTORY_PAGE_MAX;
use kizuna_client_core::backend::{
    ChannelId, ChatMessage, History, LinkCard, Mentions, MessageKind, ReactionCount, SavedItem,
    ThreadSummary,
};
use serde::{Deserialize, Serialize};

use super::body::{self, BodyValue};
use super::files::{self, FileValue};
use super::record::{id, parse, parse_all};

/// The most of each a kept page may hold: a page.
const PAGE: usize = HISTORY_PAGE_MAX as usize;

#[derive(Serialize, Deserialize)]
pub(super) struct PageValue {
    messages: Vec<MessageValue>,
    more_before: bool,
    /// Where the window's run ended: what the resync starts from.
    last_seq: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    quoted: Vec<MessageValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    threads: Vec<ThreadValue>,
    /// Which of `messages` you saved, done ones too (G37), kept only when
    /// every one of them was known: the rest aren't saved. Absent (or kept
    /// before marks were): every mark comes back unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    marks: Option<Vec<SavedValue>>,
}

#[derive(Serialize, Deserialize)]
struct SavedValue {
    message: String,
    saved_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remind_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reminded_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    done_ms: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct MessageValue {
    id: String,
    seq: u64,
    author: String,
    kind: KindValue,
    at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mentions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    roles: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    everyone: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    here: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reactions: Vec<(String, u32, bool)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edited_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thread: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from_thread: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pinned: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cards: Vec<CardValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<FileValue>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
enum KindValue {
    Text { body: BodyValue },
    Joined,
    Pinned { message: String },
    Unreadable,
    Deleted,
}

#[derive(Serialize, Deserialize)]
struct CardValue {
    url: String,
    site: String,
    title: String,
    description: String,
}

#[derive(Serialize, Deserialize)]
struct ThreadValue {
    thread: String,
    root: String,
    replies: u32,
    last_reply_ms: i64,
    recent: Vec<String>,
    last_message_seq: u64,
}

/// `page` (of the window's channel) as kept; its `saved` as its marks if
/// `marked` (every message's mark known), else no marks.
pub(super) fn encode(page: &History, marked: bool) -> PageValue {
    PageValue {
        messages: page.messages.iter().map(message).collect(),
        more_before: page.more_before,
        last_seq: page.last_seq,
        quoted: page.quoted.iter().map(message).collect(),
        threads: page
            .threads
            .iter()
            .map(|t| ThreadValue {
                thread: id(t.thread),
                root: id(t.root),
                replies: t.reply_count,
                last_reply_ms: t.last_reply_at_ms,
                recent: t.recent_authors.iter().map(|p| id(*p)).collect(),
                last_message_seq: t.last_message_seq,
            })
            .collect(),
        marks: marked.then(|| {
            page.saved
                .iter()
                .map(|s| SavedValue {
                    message: id(s.message),
                    saved_ms: s.saved_at_ms,
                    remind_ms: s.remind_at_ms,
                    reminded_ms: s.reminded_at_ms,
                    done_ms: s.done_at_ms,
                })
                .collect()
        }),
    }
}

fn message(m: &ChatMessage) -> MessageValue {
    let kind = match &m.kind {
        MessageKind::Text(b) => KindValue::Text {
            body: body::encode(b),
        },
        MessageKind::Joined => KindValue::Joined,
        MessageKind::Pinned { message } => KindValue::Pinned {
            message: id(*message),
        },
        MessageKind::Unreadable => KindValue::Unreadable,
        MessageKind::Deleted => KindValue::Deleted,
    };
    MessageValue {
        id: id(m.id),
        seq: m.seq,
        author: id(m.author_id),
        kind,
        at_ms: m.created_at_ms,
        reply_to: m.reply_to.map(id),
        mentions: m.mentions.people.iter().map(|p| id(*p)).collect(),
        roles: m.mentions.roles.iter().map(|r| id(*r)).collect(),
        everyone: m.mentions.everyone,
        here: m.mentions.here,
        reactions: m
            .reactions
            .iter()
            .map(|r| (r.emoji.clone(), r.count, r.me))
            .collect(),
        edited_ms: m.edited_at_ms,
        thread: m.thread.map(id),
        from_thread: m.from_thread.map(id),
        pinned: m.pinned,
        cards: m
            .link_cards
            .iter()
            .map(|c| CardValue {
                url: c.url.clone(),
                site: c.site.clone(),
                title: c.title.clone(),
                description: c.description.clone(),
            })
            .collect(),
        files: m.attachments.iter().map(files::encode).collect(),
    }
}

/// `channel`'s page kept in `value`: at most a page of messages, in
/// order and within its run, each read back as it was; and whether its
/// marks were kept (`History.saved` then says which are saved, and the
/// rest aren't; else every mark is unknown).
///
/// # Errors
/// What is wrong with it, for the log.
pub(super) fn decode(channel: ChannelId, value: PageValue) -> Result<(History, bool), String> {
    if value.messages.len() > PAGE
        || value.quoted.len() > PAGE
        || value.threads.len() > PAGE
        || value.marks.as_ref().is_some_and(|m| m.len() > PAGE)
    {
        return Err("more than a page".into());
    }
    let messages = value
        .messages
        .into_iter()
        .map(|m| chat_message(channel, m))
        .collect::<Result<Vec<_>, _>>()?;
    let in_order = messages.windows(2).all(|w| match w {
        [a, b] => a.seq < b.seq,
        _ => true,
    });
    if !in_order || messages.last().is_some_and(|m| m.seq > value.last_seq) {
        return Err("its messages out of order".into());
    }
    let quoted = value
        .quoted
        .into_iter()
        .map(|m| chat_message(channel, m))
        .collect::<Result<_, _>>()?;
    let threads = value
        .threads
        .into_iter()
        .map(|t| {
            Ok(ThreadSummary {
                thread: parse(&t.thread, "a thread")?,
                channel,
                root: parse(&t.root, "a thread's root")?,
                reply_count: t.replies,
                last_reply_at_ms: t.last_reply_ms,
                recent_authors: parse_all(&t.recent, "a thread's author")?,
                last_message_seq: t.last_message_seq,
            })
        })
        .collect::<Result<_, String>>()?;
    let marked = value.marks.is_some();
    let saved = value
        .marks
        .unwrap_or_default()
        .into_iter()
        .map(|s| {
            Ok(SavedItem {
                channel,
                message: parse(&s.message, "a saved message")?,
                remind_at_ms: s.remind_ms,
                reminded_at_ms: s.reminded_ms,
                done_at_ms: s.done_ms,
                saved_at_ms: s.saved_ms,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok((
        History {
            messages,
            more_before: value.more_before,
            more_after: false,
            last_seq: value.last_seq,
            quoted,
            threads,
            saved,
            // Not kept: the next page or resync says again (G107).
            followed: Vec::new(),
        },
        marked,
    ))
}

fn chat_message(channel: ChannelId, m: MessageValue) -> Result<ChatMessage, String> {
    let kind = match m.kind {
        KindValue::Text { body } => MessageKind::Text(body::decode(body)?),
        KindValue::Joined => MessageKind::Joined,
        KindValue::Pinned { message } => MessageKind::Pinned {
            message: parse(&message, "a pinned message")?,
        },
        KindValue::Unreadable => MessageKind::Unreadable,
        KindValue::Deleted => MessageKind::Deleted,
    };
    let mut out = ChatMessage::new(
        channel,
        parse(&m.id, "a message")?,
        m.seq,
        parse(&m.author, "an author")?,
        kind,
        m.at_ms,
    );
    out.reply_to = m.reply_to.map(|r| parse(&r, "a reply")).transpose()?;
    out.mentions = Mentions {
        people: parse_all(&m.mentions, "a mention")?,
        roles: parse_all(&m.roles, "a mentioned role")?,
        everyone: m.everyone,
        here: m.here,
    };
    out.reactions = m
        .reactions
        .into_iter()
        .map(|(emoji, count, me)| ReactionCount { emoji, count, me })
        .collect();
    out.edited_at_ms = m.edited_ms;
    out.thread = m.thread.map(|t| parse(&t, "a thread")).transpose()?;
    out.from_thread = m.from_thread.map(|t| parse(&t, "a thread")).transpose()?;
    out.pinned = m.pinned;
    out.link_cards = m
        .cards
        .into_iter()
        .map(|c| LinkCard {
            url: c.url,
            site: c.site,
            title: c.title,
            description: c.description,
        })
        .collect();
    out.attachments = m
        .files
        .into_iter()
        .map(|f| files::decode(channel, f))
        .collect::<Result<_, _>>()?;
    Ok(out)
}
