//! The composer's draft as the engine keeps it (`messaging.update_draft`,
//! [`Topic::Drafts`]): one per conversation, synced across your devices.
//!
//! **Whole snapshots.** Each change is the whole draft (a rich-text
//! document exported whole, [`Document::export`]) replacing every update
//! before it (`replaces_seq`: the last number known here). So the newest
//! update is always the whole draft, and restoring one reads only that:
//! two devices' documents are never merged into one (they would be two
//! histories, and their text would come out twice). The last change to
//! reach the server wins, as the plan's drafts do.
//!
//! - A draft over the contract's `DRAFT_UPDATE_MAX` isn't kept
//!   ([`TOO_BIG_TO_SAVE`](super::words::TOO_BIG_TO_SAVE)); the host keeps
//!   it in memory and says so once.
//! - An empty composer clears the draft everywhere (and so does a send).
//!
//! [`Topic::Drafts`]: kizuna_client_engine::Topic::Drafts

use std::time::Duration;

use kizuna_client_core::backend::messaging::limits::DRAFT_UPDATE_MAX;
use kizuna_client_core::backend::{ChannelId, DraftChange, DraftUpdate};
use kizuna_client_engine::{Intent, MessagingIntent};
use kizuna_rich_text::{Document, Fragment};

/// Why a draft wasn't kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotKept {
    /// Over `DRAFT_UPDATE_MAX` once exported.
    TooBig,
    /// The document couldn't be written out (never expected).
    Unwritable,
}

/// How long after the last change a draft syncs: a pause in typing, not each key.
pub const SYNC_AFTER: Duration = Duration::from_secs(1);

/// The change that makes `channel`'s draft `fragment` (an empty one
/// clears it), replacing every update up to `last_seq`.
///
/// # Errors
/// [`NotKept`]: the draft is too big to keep, or couldn't be written.
pub fn change(
    channel: ChannelId,
    fragment: &Fragment,
    last_seq: u64,
) -> Result<DraftChange, NotKept> {
    if fragment.is_empty() {
        return Ok(cleared(channel));
    }
    let update = Document::from_fragment(fragment)
        .export()
        .map_err(|_| NotKept::Unwritable)?;
    if update.len() > DRAFT_UPDATE_MAX {
        return Err(NotKept::TooBig);
    }
    Ok(DraftChange {
        channel,
        update,
        replaces_seq: last_seq,
        clear: false,
    })
}

/// The change that empties `channel`'s draft everywhere (sent, or the
/// composer emptied).
#[must_use]
pub fn cleared(channel: ChannelId) -> DraftChange {
    DraftChange {
        channel,
        update: Vec::new(),
        replaces_seq: 0,
        clear: true,
    }
}

/// `change` as the engine's intent.
#[must_use]
pub fn intent(change: DraftChange) -> Intent {
    Intent::Messaging(MessagingIntent::UpdateDraft { change })
}

/// The draft its updates hold: the newest, which is the whole draft (see
/// the module's docs). `None`: no draft, an empty one, or one that can't
/// be read (from a newer app, say).
#[must_use]
pub fn restored(updates: &[DraftUpdate]) -> Option<Fragment> {
    let newest = updates.iter().max_by_key(|u| u.seq)?;
    let fragment = Document::import(&newest.update).ok()?.to_fragment();
    (!fragment.is_empty()).then_some(fragment)
}
