//! Drafts synced across the person's devices (slice 6.4): one per
//! conversation, a Loro document on the apps whose updates the server
//! keeps and numbers without reading them. The document itself is the
//! composer's; these are the updates and where each draft is.

use kizuna_contract_messaging::drafts as draft_rules;

use crate::backend::{ChannelId, WorkspaceId};

/// Where one of the person's drafts is (the catalog's `Draft`, its head).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftHead {
    pub channel: ChannelId,
    /// `None`: a DM.
    pub workspace: Option<WorkspaceId>,
    /// The newest update's number.
    pub last_seq: u64,
    /// The number it was last cleared at (0: never).
    pub cleared_seq: u64,
    /// Nothing in it now.
    pub empty: bool,
    pub updated_at_ms: i64,
}

/// One numbered update of a draft (a Loro update or snapshot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftUpdate {
    pub seq: u64,
    pub update: Vec<u8>,
}

/// A draft's updates after a number, with its head as of them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    /// `None`: never drafted.
    pub head: Option<DraftHead>,
    /// In order.
    pub updates: Vec<DraftUpdate>,
}

/// One change to the person's draft of a conversation
/// (`messaging.update_draft`): an update, a snapshot replacing the updates
/// up to a number, or clearing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftChange {
    pub channel: ChannelId,
    /// 1 to [`draft_rules::DRAFT_UPDATE_MAX`] bytes; empty to clear.
    pub update: Vec<u8>,
    /// A snapshot replacing the updates up to this number; 0: an update.
    pub replaces_seq: u64,
    /// Empty it everywhere (sent, or the composer cleared).
    pub clear: bool,
}

/// The server's words for a change it can't take as asked (an empty or
/// too big update, or one sent with `clear`): its `INVALID` "malformed".
pub const MALFORMED: &str = "The request was malformed.";

impl DraftChange {
    /// Checked as the server checks it: exactly one of an update (or
    /// snapshot) and clearing, an update of 1 to
    /// [`draft_rules::DRAFT_UPDATE_MAX`] bytes.
    ///
    /// # Errors
    /// [`MALFORMED`], as the server says it.
    pub fn check(&self) -> Result<(), &'static str> {
        let fits = if self.clear {
            self.update.is_empty() && self.replaces_seq == 0
        } else {
            (1..=draft_rules::DRAFT_UPDATE_MAX).contains(&self.update.len())
        };
        if fits { Ok(()) } else { Err(MALFORMED) }
    }
}

/// The person's draft changed on another of their devices
/// (`messaging.draft_updated`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftPushed {
    pub channel: ChannelId,
    pub seq: u64,
    /// Empty when cleared.
    pub update: Vec<u8>,
    /// A snapshot replacing the updates up to this number (0: an update).
    pub replaces_seq: u64,
    /// Emptied: drop the copy here (`seq` is the number it was cleared at).
    pub cleared: bool,
}
