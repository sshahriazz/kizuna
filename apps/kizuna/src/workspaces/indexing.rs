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
//! - **Its watermark** (follow-up of 12.2): the time of the newest event
//!   it applied, saved every few seconds (`infra.watermarks`), where the
//!   search catch-up starts (`search_backfill.rs`).
//! - **In batches** ([`Workspaces::index_messages`]): the catch-up and the
//!   reindex read, open and write a page of messages together.
//! - **Down is not poison:** the index, Postgres or OpenBao failing pauses
//!   the consumer and the event waits ([`Failure::Unavailable`]); only a
//!   malformed event or a refused document is retried toward the DLQ.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use kizuna_contract_events::{
    self as events, AuthorErased, EventEnvelope, Message as _, MessageChanged,
};
use kizuna_contract_messaging::{self as contract, search::Has};
use uuid::Uuid;

use kizuna_module_infra::Watermarks;
use kizuna_module_messaging::Stored;

use super::{Error, Workspaces, unavailable};
use crate::events::{Delivered, Failure, Handler};
use crate::search::{Change, Doc, IndexError, MessageIndex};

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
        at: (Uuid, Uuid),
        version: i64,
    ) -> Result<(), Failure> {
        self.index_messages(index, &[(at, version)]).await
    }

    /// The same for each of `messages` (`(channel, id)` and the version),
    /// read, opened and written together.
    ///
    /// # Errors
    /// As the module says.
    pub async fn index_messages(
        &self,
        index: &dyn MessageIndex,
        messages: &[((Uuid, Uuid), i64)],
    ) -> Result<(), Failure> {
        if messages.is_empty() {
            return Ok(());
        }
        let wanted: Vec<(Uuid, Uuid)> = messages.iter().map(|(at, _)| *at).collect();
        let mut stored: HashMap<(Uuid, Uuid), Stored> = self
            .messaging
            .quoted(&wanted)
            .await
            .map_err(|e| down(unavailable(e)))?
            .into_iter()
            .map(|m| ((m.channel_id, m.id), m))
            .collect();
        let mut rows = Vec::with_capacity(messages.len());
        let mut gone = Vec::new();
        for &(at, version) in messages {
            match stored.remove(&at) {
                Some(m) => rows.push((m, version)),
                None => gone.push(Change::Remove { id: at.1, version }),
            }
        }
        let mut changes = self.changes_of(rows).await?;
        changes.extend(gone);
        index.write_all(&changes).await.map_err(failure)
    }

    /// What the index should hold for each of `rows` (a stored message and
    /// the version to write it at): its document, or its removal for a
    /// deleted, unreadable or system message, or one whose channel is gone.
    ///
    /// # Errors
    /// As the module says.
    pub(super) async fn changes_of(
        &self,
        rows: Vec<(Stored, i64)>,
    ) -> Result<Vec<Change>, Failure> {
        let mut channels: Vec<Uuid> = rows.iter().map(|(m, _)| m.channel_id).collect();
        channels.sort_unstable();
        channels.dedup();
        let places = self.places(&channels).await.map_err(down)?;
        let mut out = Vec::with_capacity(rows.len());
        let (mut open, mut versions) = (Vec::new(), Vec::new());
        for (m, version) in rows {
            if m.deleted || !m.kind.has_body() || !places.contains_key(&m.channel_id) {
                out.push(Change::Remove { id: m.id, version });
            } else {
                versions.push((m.channel_id, m.id, version));
                open.push(m);
            }
        }
        let opened = self.open_all(open).await.map_err(down)?;
        for (m, (channel, id, version)) in opened.into_iter().zip(versions) {
            let parent = self.asked_of(channel);
            let thread = (parent != channel).then_some(channel);
            let workspace = places.get(&channel).and_then(|p| p.workspace());
            let doc = Some(m)
                .filter(|m| !m.unreadable)
                .and_then(|m| doc_of(&m, (parent, thread, workspace), version));
            out.push(match doc {
                Some(doc) => Change::Put(doc),
                None => Change::Remove { id, version },
            });
        }
        Ok(out)
    }
}

/// The watermark is saved at most this often (a catch-up starts a margin
/// before it, so a few seconds unsaved cost nothing).
const WATERMARK_EVERY: Duration = Duration::from_secs(5);

/// The indexer as a consumer.
pub struct Indexer {
    workspaces: Workspaces,
    index: Arc<dyn MessageIndex>,
    ready: AtomicBool,
    watermarks: Watermarks,
    /// The newest event applied (ms) and when the watermark was saved.
    newest: Mutex<(i64, Option<Instant>)>,
}

impl Indexer {
    #[must_use]
    pub fn new(workspaces: Workspaces, index: Arc<dyn MessageIndex>) -> Self {
        Self {
            watermarks: Watermarks::new(workspaces.pool.clone()),
            workspaces,
            index,
            ready: AtomicBool::new(false),
            newest: Mutex::new((0, None)),
        }
    }

    /// Notes an event of `occurred_ms` applied, and saves the watermark if
    /// it is due (a failure to save is only logged: the next one saves).
    async fn applied(&self, occurred_ms: i64) {
        let due = {
            let mut newest = self.newest.lock().unwrap_or_else(PoisonError::into_inner);
            newest.0 = newest.0.max(occurred_ms);
            let due = newest.1.is_none_or(|at| at.elapsed() >= WATERMARK_EVERY);
            if due {
                newest.1 = Some(Instant::now());
            }
            due.then_some(newest.0)
        };
        if let Some(at) = due.filter(|at| *at > 0)
            && let Err(e) = self.watermarks.raise(INDEXER, at).await
        {
            tracing::warn!(error = %e, "search watermark not saved");
        }
    }
}

fn bad(e: &dyn std::fmt::Display) -> Failure {
    Failure::Failed(format!("malformed event: {e}"))
}

/// The person an `author_erased` event names.
fn erased(envelope: &EventEnvelope) -> Result<Uuid, Failure> {
    let erased = AuthorErased::decode(envelope.payload.as_slice()).map_err(|e| bad(&e))?;
    Uuid::from_slice(&erased.principal_id).map_err(|e| bad(&e))
}

/// The message an event names, and its change's seq.
fn named(envelope: &EventEnvelope) -> Result<((Uuid, Uuid), i64), Failure> {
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
        let envelope = EventEnvelope::decode(event.payload.as_ref()).map_err(|e| bad(&e))?;
        if event
            .subject
            .ends_with(&format!(".{}", events::AUTHOR_ERASED))
        {
            let author = erased(&envelope)?;
            self.index.remove_by_author(author).await.map_err(failure)?;
        } else {
            let (at, version) = named(&envelope)?;
            self.workspaces
                .index_message(self.index.as_ref(), at, version)
                .await?;
        }
        self.applied(envelope.occurred_at_ms).await;
        Ok(())
    }
}
