//! The messages store's tests: shared helpers (a channel as the server
//! keeps it, and a stand-in for the caller that sends what the store
//! wants), then by subject: `history` (pages and live messages),
//! `sending` (your messages on their way), `subscribing`, `changes`
//! (edits, reactions, pins, threads, held sends, slow mode, resync),
//! `gaps` (O1), and `cache` (the windows kept between runs, O5).

use kizuna_client_core::backend::{History, HistoryAnchor, MessageKind, Push};

use crate::test_id as id;

use super::*;

mod cache;
mod changes;
mod gaps;
mod history;
mod sending;
mod singles;
mod subscribing;

const PAGE: usize = messages::HISTORY_PAGE_MAX as usize;

/// Channel `name`.
fn ch(name: &str) -> ChannelId {
    id(name)
}

/// The signed-in person.
fn me() -> PersonId {
    id("me")
}

/// Person `name`.
fn person(name: &str) -> PersonId {
    id(name)
}

/// Message `name`, arrived from the server.
fn server(name: &str) -> MessageKey {
    MessageKey::Server(id(name))
}

fn message(channel: &str, name: &str, seq: u64) -> ChatMessage {
    ChatMessage::new(
        ch(channel),
        id(name),
        seq,
        id(&format!("author-{}", seq % 3)),
        MessageKind::Text(format!("message {seq}").into()),
        1,
    )
}

/// A channel as the server keeps it: `seq` n is message `m{n}`.
struct Channel {
    name: &'static str,
    last: u64,
}

impl Channel {
    fn message(&self, seq: u64) -> ChatMessage {
        message(self.name, &format!("m{seq}"), seq)
    }

    /// A page, read as the server reads it.
    fn page(&self, anchor: &HistoryAnchor) -> Reply {
        let len = self.last;
        let limit = PAGE as u64;
        let (lo, hi) = match anchor {
            HistoryAnchor::Latest => (len.saturating_sub(limit) + 1, len),
            HistoryAnchor::Before(seq) => {
                let end = seq.saturating_sub(1).min(len);
                (end.saturating_sub(limit) + 1, end)
            }
            HistoryAnchor::After(seq) => (seq + 1, (seq + limit).min(len)),
            HistoryAnchor::AroundSeq(_) | HistoryAnchor::AroundId(_) => unreachable!(),
        };
        Reply::Messaging(MessagingReply::History(History {
            messages: (lo..=hi).map(|seq| self.message(seq)).collect(),
            more_before: lo > 1,
            more_after: hi < len,
            last_seq: len,
            quoted: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }))
    }
}

/// Sends what the store wants (ids from 100 on); the requests, in order.
fn send(s: &mut Messages, next: &mut CommandId) -> Vec<(CommandId, HistoryAnchor)> {
    s.take_pages()
        .into_iter()
        .map(|(channel, page, anchor)| {
            *next += 1;
            s.asked_page(*next, channel, page);
            (*next, anchor)
        })
        .collect()
}

/// Answers every page wanted, and the pages those want in turn.
fn serve(s: &mut Messages, c: &Channel, next: &mut CommandId) -> Vec<HistoryAnchor> {
    let mut asked = Vec::new();
    loop {
        let sent = send(s, next);
        if sent.is_empty() {
            return asked;
        }
        for (id, anchor) in sent {
            s.replied(id, &Ok(c.page(&anchor)));
            asked.push(anchor);
        }
    }
}

fn seqs(s: &Messages, channel: &str) -> Vec<u64> {
    s.get(ch(channel)).iter().map(|m| m.seq).collect()
}

fn span(s: &Messages, channel: &str) -> (u64, u64, usize) {
    let all = seqs(s, channel);
    (all[0], *all.last().unwrap(), all.len())
}

fn window<'a>(s: &'a Messages, channel: &str) -> &'a Window {
    s.window(ch(channel)).unwrap()
}

/// A store with `general` open and its newest page in.
fn opened(c: &Channel) -> (Messages, CommandId) {
    let mut s = Messages::default();
    let mut next = 100;
    s.opened(ch(c.name));
    assert!(!window(&s, c.name).is_loaded());
    serve(&mut s, c, &mut next);
    (s, next)
}

/// The reply to a send to #general: message `message`, `seq`.
fn sent(message: &str, seq: u64) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(MessagingReply::MessageSent {
        id: id::<ChatMessage>(message),
        seq,
        created_at_ms: 9,
        channel: ch("general"),
        next_post_at_ms: None,
    }))
}

/// Message `name`'s id.
fn mid(name: &str) -> MessageId {
    id(name)
}
