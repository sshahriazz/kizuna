//! The search indexer (slice 12.2; docs/03 §5.8 and §9.3): a durable
//! JetStream consumer (`search`) of `EVT_MESSAGING`'s `message_changed`
//! events, keeping the message index in step.
//!
//! - **The message as it is now:** each event names a message; the
//!   indexer reads its row from Postgres (the truth), opens it with its
//!   data key (as history does; the index holds plaintext terms, so it
//!   decrypts what it indexes) and writes the document, or removes it for
//!   a deleted, unreadable or system message. So an event read twice, late
//!   or out of order does no harm, and the version (the change's channel
//!   seq) keeps an older write from replacing a newer one.
//! - **Thread messages** are indexed under their parent channel, with the
//!   thread's id beside it (docs/03 §5.8).
//! - **What a message has:** `file` (any attachment), `image` (an image
//!   attachment), `link` (link cards, or a link in its words), `pin`.
//! - **An erased person** (14.2): their `author_erased` event removes
//!   every document they wrote ([`MessageIndex::remove_by_author`]).
//! - **Down is not poison:** the index, Postgres or OpenBao failing pauses
//!   the consumer and the event waits ([`Failure::Unavailable`]); only a
//!   malformed event or a refused document is retried toward the DLQ.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kizuna_contract_events::{
    self as events, AuthorErased, EventEnvelope, Message as _, MessageChanged,
};
use kizuna_contract_messaging::{self as contract, search::Has};
use uuid::Uuid;

use super::{Error, Workspaces};
use crate::events::{Delivered, Failure, Handler};
use crate::search::{Doc, IndexError, MessageIndex};

/// The durable consumer's name.
pub const INDEXER: &str = "search";

fn failure(e: IndexError) -> Failure {
    match e {
        IndexError::Unavailable(why) => Failure::Unavailable(why),
        IndexError::Rejected(why) => Failure::Failed(why),
    }
}

fn down(e: Error) -> Failure {
    match e {
        Error::Unavailable(why) | Error::Down(_, why) => Failure::Unavailable(why),
        other => Failure::Failed(other.to_string()),
    }
}

/// The index document of `m`, opened (`channel`: its parent channel for a
/// thread message, `thread` then its thread).
pub(super) fn doc_of(
    m: &contract::ChatMessage,
    (channel, thread, workspace): (Uuid, Option<Uuid>, Option<Uuid>),
    version: i64,
) -> Option<Doc> {
    let id = |b: &[u8]| Uuid::from_slice(b).ok();
    let body = m.body.as_ref().map(|b| b.text.clone()).unwrap_or_default();
    let mut has = Vec::new();
    if !m.attachments.is_empty() {
        has.push(Has::File);
    }
    if m.attachments
        .iter()
        .any(|a| a.content_type.starts_with("image/"))
    {
        has.push(Has::Image);
    }
    let lower = body.to_lowercase();
    if !m.link_cards.is_empty() || lower.contains("http://") || lower.contains("https://") {
        has.push(Has::Link);
    }
    if m.pinned {
        has.push(Has::Pin);
    }
    Some(Doc {
        message: id(&m.id)?,
        channel,
        thread,
        workspace,
        author: id(&m.author_id)?,
        created_at_ms: m.created_at_ms,
        body,
        has,
        mentions: m.mention_user_ids.iter().filter_map(|u| id(u)).collect(),
        version,
    })
}

impl Workspaces {
    /// Brings message `(channel, id)`'s document up to date as of change
    /// `version`.
    ///
    /// # Errors
    /// As the module says.
    pub async fn index_message(
        &self,
        index: &dyn MessageIndex,
        (channel, id): (Uuid, Uuid),
        version: i64,
    ) -> Result<(), Failure> {
        let stored = self.stored((channel, id)).await.map_err(down)?;
        let Some(stored) = stored.filter(|m| !m.deleted && m.kind.has_body()) else {
            return index.remove(id, version).await.map_err(failure);
        };
        let Some(place) = self
            .places(&[channel])
            .await
            .map_err(down)?
            .remove(&channel)
        else {
            return index.remove(id, version).await.map_err(failure);
        };
        let parent = self.asked_of(channel);
        let thread = (parent != channel).then_some(channel);
        let opened = self.open_all(vec![stored]).await.map_err(down)?.pop();
        let doc = opened
            .filter(|m| !m.unreadable)
            .and_then(|m| doc_of(&m, (parent, thread, place.workspace()), version));
        match doc {
            Some(doc) => index.put(&doc).await.map_err(failure),
            None => index.remove(id, version).await.map_err(failure),
        }
    }
}

/// The indexer as a consumer.
pub struct Indexer {
    workspaces: Workspaces,
    index: Arc<dyn MessageIndex>,
    ready: AtomicBool,
}

impl Indexer {
    #[must_use]
    pub fn new(workspaces: Workspaces, index: Arc<dyn MessageIndex>) -> Self {
        Self {
            workspaces,
            index,
            ready: AtomicBool::new(false),
        }
    }
}

fn bad(e: &dyn std::fmt::Display) -> Failure {
    Failure::Failed(format!("malformed event: {e}"))
}

/// The person an `author_erased` event names.
fn erased(payload: &[u8]) -> Result<Uuid, Failure> {
    let envelope = EventEnvelope::decode(payload).map_err(|e| bad(&e))?;
    let erased = AuthorErased::decode(envelope.payload.as_slice()).map_err(|e| bad(&e))?;
    Uuid::from_slice(&erased.principal_id).map_err(|e| bad(&e))
}

/// The message an event names, and its change's seq.
fn named(payload: &[u8]) -> Result<((Uuid, Uuid), i64), Failure> {
    let envelope = EventEnvelope::decode(payload).map_err(|e| bad(&e))?;
    let changed = MessageChanged::decode(envelope.payload.as_slice()).map_err(|e| bad(&e))?;
    let channel = Uuid::from_slice(&changed.channel_id).map_err(|e| bad(&e))?;
    let message = Uuid::from_slice(&changed.message_id).map_err(|e| bad(&e))?;
    Ok(((channel, message), changed.seq))
}

impl Handler for Indexer {
    fn name(&self) -> &'static str {
        INDEXER
    }

    fn stream(&self) -> &'static events::StreamSpec {
        events::messaging_stream()
    }

    fn subjects(&self) -> Vec<String> {
        vec![
            format!("evt.messaging.*.{}", events::MESSAGE_CHANGED),
            format!("evt.messaging.*.{}", events::AUTHOR_ERASED),
        ]
    }

    async fn handle(&self, event: &Delivered) -> Result<(), Failure> {
        if !self.ready.load(Ordering::Acquire) {
            self.index.ensure().await.map_err(failure)?;
            self.ready.store(true, Ordering::Release);
        }
        if event
            .subject
            .ends_with(&format!(".{}", events::AUTHOR_ERASED))
        {
            let author = erased(&event.payload)?;
            return self.index.remove_by_author(author).await.map_err(failure);
        }
        let (at, version) = named(&event.payload)?;
        self.workspaces
            .index_message(self.index.as_ref(), at, version)
            .await
    }
}
