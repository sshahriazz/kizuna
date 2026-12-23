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
//! - The message it replies to is part of it ([`ReplyTo`]), kept beside
//!   the words in the same document: the contract carries a draft's bytes
//!   without reading them, so nothing changes there.
//! - Until the server has it, a draft is kept on this device too
//!   ([`keep`], [`KeptDraft`]), so quitting offline loses none. One over the
//!   contract's `DRAFT_UPDATE_MAX` stays only there
//!   ([`TOO_BIG_TO_SYNC`](super::words::TOO_BIG_TO_SYNC), said once).
//! - One the server couldn't be told of (typed offline, or in a run
//!   before) is compared with the server's as a connection opens: the
//!   later change wins ([`later`]).
//! - An empty composer clears the draft everywhere (and so does a send).
//!
//! [`Topic::Drafts`]: kizuna_client_engine::Topic::Drafts

use std::time::Duration;

use kizuna_client_core::backend::messaging::limits::DRAFT_UPDATE_MAX;
use kizuna_client_core::backend::{
    ChannelId, DraftChange, DraftHead, DraftUpdate, MessageId, PersonId,
};
use kizuna_client_engine::{Intent, KeptDraft, MessagingIntent};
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

/// How soon a change is on this device, however long the typing goes on: a crash loses no more
/// than this.
pub const KEPT_WITHIN: Duration = Duration::from_secs(1);

/// The message a draft replies to, and who wrote it (its bar names them
/// before the message is loaded here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReplyTo {
    pub message: MessageId,
    pub author: PersonId,
}

/// One conversation's draft: its words, and the message they reply to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub words: Fragment,
    pub reply_to: Option<ReplyTo>,
}

impl Draft {
    /// No words: nothing to keep across devices (choosing Reply alone isn't
    /// a draft; this app still remembers it).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The same words, whatever spaces end them, replying to the same
    /// message.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.reply_to.map(|r| r.message) == other.reply_to.map(|r| r.message)
            && self.words.clone().trimmed() == other.words.clone().trimmed()
    }
}

/// The names a draft's document keeps its reply under
/// ([`Document::set_note`]): an app that doesn't know them reads the words.
const REPLY_TO: &str = "reply_to";
const REPLY_AUTHOR: &str = "reply_author";

/// `draft` as bytes: what syncs, and what this device keeps.
///
/// # Errors
/// [`NotKept::Unwritable`].
pub fn pack(draft: &Draft) -> Result<Vec<u8>, NotKept> {
    let doc = Document::from_fragment(&draft.words);
    if let Some(to) = draft.reply_to {
        doc.set_note(REPLY_TO, Some(&to.message.to_string()))
            .and_then(|()| doc.set_note(REPLY_AUTHOR, Some(&to.author.to_string())))
            .map_err(|_| NotKept::Unwritable)?;
    }
    doc.export().map_err(|_| NotKept::Unwritable)
}

/// The draft [`pack`] wrote; `None` if it can't be read (from a newer app,
/// say).
#[must_use]
pub fn unpack(bytes: &[u8]) -> Option<Draft> {
    let doc = Document::import(bytes).ok()?;
    let message = doc.note(REPLY_TO).and_then(|id| id.parse().ok());
    let author = doc.note(REPLY_AUTHOR).and_then(|id| id.parse().ok());
    Some(Draft {
        words: doc.to_fragment(),
        reply_to: message
            .zip(author)
            .map(|(message, author)| ReplyTo { message, author }),
    })
}

/// The change that makes `channel`'s draft `draft`, packed as `bytes` (an
/// empty one clears it), replacing every update up to `last_seq`.
///
/// # Errors
/// [`NotKept::TooBig`]: over what the server keeps.
pub fn change(
    channel: ChannelId,
    draft: &Draft,
    bytes: &[u8],
    last_seq: u64,
) -> Result<DraftChange, NotKept> {
    if draft.is_empty() {
        return Ok(cleared(channel));
    }
    if bytes.len() > DRAFT_UPDATE_MAX {
        return Err(NotKept::TooBig);
    }
    Ok(DraftChange {
        channel,
        update: bytes.to_vec(),
        replaces_seq: last_seq,
        clear: false,
    })
}

/// Which of two drafts of one conversation to go on with, as a connection
/// opens with one here the server didn't have ([`KeptDraft`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Later {
    /// This device's: it goes to the server.
    Here,
    /// The server's: changed (or sent) on another device since.
    Elsewhere,
}

/// The one changed last: the server's only if it has a change this draft
/// wasn't written after, made later than this one was typed. A change has
/// a new number, except emptying the draft, which leaves the number it
/// had. `head`: the server's draft (`None`: never drafted there).
///
/// Two clocks are compared: this computer's (when it was typed) and the
/// server's (when it took the change). The connection doesn't say how far
/// they are apart, so a computer whose clock is wrong is wrong here too
/// (docs/04 §9.3 *Drafts*); no clock is asked where the number says that
/// nothing changed.
#[must_use]
pub fn later(kept: &KeptDraft, head: Option<&DraftHead>) -> Later {
    let changed = |head: &DraftHead| {
        head.last_seq > kept.after_seq
            || (head.last_seq == kept.after_seq && head.empty && !kept.after_clear)
    };
    match head {
        Some(head) if changed(head) && head.updated_at_ms > kept.written_at_ms => Later::Elsewhere,
        _ => Later::Here,
    }
}

/// `draft` kept on this device until the server has it (`None`: it has).
#[must_use]
pub fn keep(channel: ChannelId, draft: Option<KeptDraft>) -> Intent {
    Intent::Messaging(MessagingIntent::KeepDraft { channel, draft })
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
pub fn restored(updates: &[DraftUpdate]) -> Option<Draft> {
    let newest = updates.iter().max_by_key(|u| u.seq)?;
    unpack(&newest.update).filter(|draft| !draft.is_empty())
}
