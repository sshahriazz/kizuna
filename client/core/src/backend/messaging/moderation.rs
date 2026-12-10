//! Held messages for moderators (slice 10.4), a workspace's numbers
//! (4.6), who is typing (8.2) and message search (12.2).

use std::time::Duration;

use kizuna_contract_messaging::search as search_rules;

use crate::backend::{ChannelId, ChatMessage, Id, MessageId, PersonId, WorkspaceId};

/// A held message's id.
pub type HeldId = Id<HeldMessage>;

/// Where a held message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldStatus {
    /// Waiting for a moderator.
    Pending,
    /// Posted: [`HeldMessage::message`] is what it became.
    Approved,
    /// Dropped (its words gone).
    Rejected,
}

/// A message automod held until a moderator looks: the catalog's `HeldMessage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMessage {
    pub id: HeldId,
    pub workspace: WorkspaceId,
    pub channel: ChannelId,
    pub author: PersonId,
    /// `None` once rejected, or when it can't be opened now.
    pub text: Option<String>,
    pub reply_to: Option<MessageId>,
    /// The listed word it matched.
    pub matched: String,
    pub status: HeldStatus,
    pub held_at_ms: i64,
    pub decided_by: Option<PersonId>,
    pub decided_at_ms: Option<i64>,
    /// Why it was rejected (may be empty).
    pub reason: String,
    /// Approved: the message it became.
    pub message: Option<MessageId>,
}

/// Which held messages `messaging.fetch_held_messages` asks for: a
/// workspace's pending ones, oldest first, a page at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldQuery {
    pub workspace: WorkspaceId,
    /// The next page: after this one.
    pub after: Option<HeldId>,
    /// 0: [`super::limits::HELD_PAGE_DEFAULT`]; at most
    /// [`super::limits::HELD_PAGE_MAX`].
    pub limit: u32,
}

/// A page of the review queue.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeldPage {
    pub held: Vec<HeldMessage>,
    pub more: bool,
    /// Pending in the workspace, in every channel.
    pub total: u32,
}

/// A workspace's numbers (Workspace settings → Overview): the catalog's `WorkspaceStats`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceStats {
    pub workspace: WorkspaceId,
    /// Posted in the last 7 UTC days, today included.
    pub messages_this_week: u64,
    pub channel_count: u32,
    pub member_count: u32,
    /// Messages are counted up to here (Unix ms).
    pub as_of_ms: i64,
}

/// Someone started typing in a conversation (`messaging.typing_started`):
/// the catalog's `TypingState`, shown until `expires_in` after it came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typing {
    pub channel: ChannelId,
    pub person: PersonId,
    pub expires_in: Duration,
}

/// A message search (`messaging.search_messages`): words, phrases and
/// filters, a page at a time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchQuery {
    pub query: String,
    /// `None`: everywhere the person is, DMs included.
    pub workspace: Option<WorkspaceId>,
    /// 0: [`super::limits::SEARCH_LIMIT_DEFAULT`]; at most
    /// [`super::limits::SEARCH_LIMIT_MAX`].
    pub limit: u32,
    /// The page before's `next_cursor` (empty: the first page).
    pub cursor: String,
}

impl SearchQuery {
    /// Checked by the contract's query syntax, the server's own.
    ///
    /// # Errors
    /// The rule broken, in the server's words.
    pub fn check(&self) -> Result<(), &'static str> {
        search_rules::parse(&self.query).map(|_| ())
    }
}

/// One search result: the message as history carries it, its snippet
/// and the parts that matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageHit {
    pub message: ChatMessage,
    /// About 200 characters of its words around the first match.
    pub snippet: String,
    /// `[start, end)` in characters of `snippet`.
    pub highlights: Vec<(u32, u32)>,
    /// The channel it is in (a thread message's parent channel).
    pub channel: ChannelId,
}

/// A page of search results, best first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MessageMatches {
    pub hits: Vec<MessageHit>,
    /// `None`: no more pages.
    pub next_cursor: Option<String>,
}
