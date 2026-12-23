//! Drafts kept on this device until the server has them (G97): what was
//! typed offline, just before quitting, or is too big to sync, so quitting
//! (or a crash) loses none.
//!
//! - **What is kept:** a draft as the composer writes it (its bytes are the
//!   composer's own: `kizuna-client-view`'s `composer::draft`), with the
//!   server's number it was written after and when, so the composer can tell
//!   which came later ([`KeptDraft`]). One per conversation, replaced as it
//!   changes (never by one written before it: two composers may write in
//!   one conversation), gone once the server has it
//!   ([`MessagingIntent::KeepDraft`](crate::MessagingIntent::KeepDraft)).
//! - **Where:** in memory, and in [`Table::Drafts`] of the store the host
//!   handed over ([`Engine::open_local`]), beside the outbox: each key is
//!   the signed-in person's id then the channel's; another person's are
//!   deleted when opened. Wiped with the store (signing out).
//! - **Bounded:** at most [`DRAFTS_MAX`], [`DRAFT_BYTES_MAX`] each and
//!   [`DRAFTS_BYTES_MAX`] together; one more is refused ([`NO_ROOM`]) and
//!   the composer says so.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{ChannelId, PersonId, Refusal};

use crate::local_store::{Batch, Entry, LocalStore, StoreError, Table};
use crate::{Effect, Engine, Outcome, Topic};

/// The most drafts kept here at once.
pub const DRAFTS_MAX: usize = 200;
/// The most bytes one may be: far past the server's 256 KiB, and quick to
/// write a second after each pause in typing.
pub const DRAFT_BYTES_MAX: usize = 4 * 1024 * 1024;
/// The most bytes they may be together.
pub const DRAFTS_BYTES_MAX: usize = 16 * 1024 * 1024;
/// Why one isn't kept.
pub const NO_ROOM: &str = "This draft can't be saved. Send it, or copy it somewhere safe.";

/// A draft the server doesn't have yet.
#[derive(Clone, PartialEq, Eq)]
pub struct KeptDraft {
    /// The composer's own bytes; an empty draft (cleared here, the server
    /// not told yet) has some too.
    pub bytes: Vec<u8>,
    /// The server's number it was written after (0: none).
    pub after_seq: u64,
    /// The server's draft was empty then (emptying one leaves its number
    /// as it was).
    pub after_clear: bool,
    /// When it was last typed in (ms since the epoch, this computer's clock).
    pub written_at_ms: i64,
}

/// How much it holds, never what.
impl std::fmt::Debug for KeptDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeptDraft")
            .field("bytes", &self.bytes.len())
            .field("after_seq", &self.after_seq)
            .field("after_clear", &self.after_clear)
            .field("written_at_ms", &self.written_at_ms)
            .finish()
    }
}

/// The drafts kept, by conversation.
pub(crate) type KeptDrafts = BTreeMap<ChannelId, KeptDraft>;

/// The layout of a kept draft's value: this byte, `after_clear` (0 or 1),
/// `after_seq` and `written_at_ms` (8 bytes each, big-endian), then the
/// composer's bytes. 1 had no `after_clear`.
const LAYOUT: u8 = 2;
const HEAD: usize = 18;

type Owner = [u8; 16];

fn key(owner: &Owner, channel: ChannelId) -> Vec<u8> {
    let mut key = owner.to_vec();
    key.extend_from_slice(channel.as_bytes());
    key
}

fn encode(draft: &KeptDraft) -> Vec<u8> {
    let mut value = Vec::with_capacity(HEAD + draft.bytes.len());
    value.extend([LAYOUT, u8::from(draft.after_clear)]);
    value.extend_from_slice(&draft.after_seq.to_be_bytes());
    value.extend_from_slice(&draft.written_at_ms.to_be_bytes());
    value.extend_from_slice(&draft.bytes);
    value
}

fn decode(value: &[u8]) -> Option<KeptDraft> {
    let (head, bytes) = value.split_at_checked(HEAD)?;
    let (layout, head) = head.split_first()?;
    let (clear, head) = head.split_first()?;
    let (seq, at) = head.split_at_checked(8)?;
    (*layout == LAYOUT && bytes.len() <= DRAFT_BYTES_MAX).then_some(KeptDraft {
        bytes: bytes.to_vec(),
        after_seq: u64::from_be_bytes(seq.try_into().ok()?),
        after_clear: *clear != 0,
        written_at_ms: i64::from_be_bytes(at.try_into().ok()?),
    })
}

/// Reads one of `owner`'s entries.
fn read(entry: &Entry, owner: &Owner) -> Option<(ChannelId, KeptDraft)> {
    let channel: [u8; 16] = entry.key.strip_prefix(owner.as_slice())?.try_into().ok()?;
    Some((ChannelId::from_bytes(channel), decode(&entry.value)?))
}

impl Engine {
    /// The draft of `channel` the server doesn't have yet, if one is kept.
    #[must_use]
    pub fn kept_draft(&self, channel: ChannelId) -> Option<&KeptDraft> {
        self.kept_drafts.get(&channel)
    }

    /// The conversations with a draft the server doesn't have yet.
    pub fn kept_draft_channels(&self) -> impl Iterator<Item = ChannelId> + '_ {
        self.kept_drafts.keys().copied()
    }

    /// Keeps `draft` for `channel` in place of the one before (unless that
    /// was written later), or (`None`) keeps none: the server has it, or
    /// there is nothing left of it.
    pub(crate) fn keep_draft(&mut self, channel: ChannelId, draft: Option<KeptDraft>) -> Outcome {
        let mut batch = Batch::new();
        match draft {
            None => {
                if self.kept_drafts.remove(&channel).is_none() {
                    return Outcome::Unchanged;
                }
                batch.delete(Table::Drafts, key(&self.drafts_owner(), channel));
            }
            Some(draft) => {
                let later = |k: &KeptDraft| k.written_at_ms > draft.written_at_ms;
                if (self.kept_drafts.get(&channel)).is_some_and(|k| *k == draft || later(k)) {
                    return Outcome::Unchanged;
                }
                if !self.has_room_for(channel, &draft) {
                    return Outcome::Refused(Refusal::Invalid(NO_ROOM.to_owned()));
                }
                batch.put(
                    Table::Drafts,
                    key(&self.drafts_owner(), channel),
                    encode(&draft),
                );
                self.kept_drafts.insert(channel, draft);
            }
        }
        self.apply_local(&batch);
        Outcome::Done
    }

    fn has_room_for(&self, channel: ChannelId, draft: &KeptDraft) -> bool {
        let others = || self.kept_drafts.iter().filter(|(c, _)| **c != channel);
        let bytes = others().fold(draft.bytes.len(), |n, (_, d)| {
            n.saturating_add(d.bytes.len())
        });
        draft.bytes.len() <= DRAFT_BYTES_MAX
            && bytes <= DRAFTS_BYTES_MAX
            && others().count() < DRAFTS_MAX
    }

    fn drafts_owner(&self) -> Owner {
        self.outbox_owner()
            .as_ref()
            .map(PersonId::as_bytes)
            .copied()
            .unwrap_or_default()
    }

    /// The drafts `store` kept for `owner` come back, and those typed
    /// before it opened go in it. What isn't theirs, or can't be read, is
    /// deleted in `batch`.
    ///
    /// # Errors
    /// The store can't be read.
    pub(crate) fn restore_drafts(
        &mut self,
        store: &dyn LocalStore,
        owner: &Owner,
        batch: &mut Batch,
    ) -> Result<(), StoreError> {
        let mut dropped = 0_usize;
        let typed: Vec<ChannelId> = self.kept_drafts.keys().copied().collect();
        for entry in store.scan(Table::Drafts, &[])? {
            match read(&entry, owner) {
                // Typed in this run already: newer.
                Some((channel, _)) if typed.contains(&channel) => {}
                Some((channel, draft)) if self.has_room_for(channel, &draft) => {
                    self.kept_drafts.insert(channel, draft);
                }
                _ => {
                    dropped += 1;
                    batch.delete(Table::Drafts, entry.key);
                }
            }
        }
        for channel in typed {
            if let Some(draft) = self.kept_drafts.get(&channel) {
                batch.put(Table::Drafts, key(owner, channel), encode(draft));
            }
        }
        if dropped > 0 {
            self.effects.push(Effect::Warn(format!(
                "the kept drafts: {dropped} someone else's or unreadable: dropped"
            )));
        }
        if !self.kept_drafts.is_empty() {
            self.topics.mark(Topic::Drafts);
        }
        Ok(())
    }
}
