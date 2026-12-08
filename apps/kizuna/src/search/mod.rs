//! Message search's index (slice 12.2; docs/03 §5.8): the port the
//! indexer writes through and the search reads, and its OpenSearch
//! adapter.
//!
//! **What the index holds** (docs/03 §5.8, the conservative reading):
//! a message's words are indexed (OpenSearch keeps their terms, so the
//! index is *Restricted*) but never stored: `_source` leaves the body out,
//! so OpenSearch can't hand the text back. Snippets are made by the
//! server from the message it decrypts for the reply. Besides the words:
//! ids (message, channel, thread, workspace, author, those it mentions),
//! when it was sent and what it has (file, link, image, pin).

pub mod cli;
pub mod opensearch;
pub mod watch;

#[cfg(test)]
pub mod memory;

use futures_util::future::BoxFuture;
use kizuna_contract_messaging::search::{Has, Query};
use uuid::Uuid;

pub use opensearch::OpenSearch;

/// One message as the index has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    pub message: Uuid,
    /// The channel it is in: a thread message's parent channel (docs/03
    /// §5.8), so the permission filter lists channels only.
    pub channel: Uuid,
    /// The thread it is in, if any.
    pub thread: Option<Uuid>,
    /// None: a DM.
    pub workspace: Option<Uuid>,
    pub author: Uuid,
    pub created_at_ms: i64,
    /// Its words (indexed, never stored).
    pub body: String,
    pub has: Vec<Has>,
    pub mentions: Vec<Uuid>,
    /// The channel seq of the change it reflects: an older one never
    /// replaces it.
    pub version: i64,
}

/// One write ([`MessageIndex::write_all`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Adds or replaces the document (unless the index has a newer
    /// version).
    Put(Doc),
    /// Removes message `id` as of `version` (gone already is fine).
    Remove { id: Uuid, version: i64 },
}

/// What a search asks the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Find<'a> {
    pub query: &'a Query,
    /// Only these channels (the caller's viewable ones, narrowed by
    /// `in:`); never empty (an empty list finds nothing without asking).
    pub channels: &'a [Uuid],
    /// Only by these people (`from:`); empty: anyone.
    pub authors: &'a [Uuid],
    pub workspace: Option<Uuid>,
    /// Ranked higher (12.2 relevance): the caller's own channels among
    /// `channels` (those they are a member of, or have read).
    pub boost_channels: &'a [Uuid],
    /// Ranked higher: the people the caller has DMs with.
    pub boost_authors: &'a [Uuid],
    /// Skip this many, then take `size`.
    pub from: u32,
    pub size: u32,
}

/// A message found, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub message: Uuid,
    pub channel: Uuid,
    pub thread: Option<Uuid>,
}

impl Found {
    /// The channel its row is in (the thread's id for a thread message).
    #[must_use]
    pub fn stored_in(&self) -> Uuid {
        self.thread.unwrap_or(self.channel)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    /// Unreachable, overloaded or failing: try again later.
    Unavailable(String),
    /// Refused what was asked (a bug, or a mapping that doesn't fit).
    Rejected(String),
}

impl std::fmt::Display for IndexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(e) => write!(f, "search index unavailable: {e}"),
            Self::Rejected(e) => write!(f, "search index refused: {e}"),
        }
    }
}

/// The message index.
pub trait MessageIndex: Send + Sync + 'static {
    /// Makes the index if it isn't there.
    fn ensure(&self) -> BoxFuture<'_, Result<(), IndexError>>;
    /// Applies `changes` (one request where the index can, a backfill's
    /// page; or one message's change).
    fn write_all<'a>(&'a self, changes: &'a [Change]) -> BoxFuture<'a, Result<(), IndexError>>;
    /// Removes every message by `author` (their erasure, 14.2), and makes
    /// the index drop their words from its files too.
    fn remove_by_author(&self, author: Uuid) -> BoxFuture<'_, Result<(), IndexError>>;
    /// The messages matching `find`, best first.
    fn find<'a>(&'a self, find: &'a Find<'a>) -> BoxFuture<'a, Result<Vec<Found>, IndexError>>;
}
