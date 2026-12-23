//! Which messages you saved (G37): for each message this device has
//! learnt about, its saved item (done ones too) or that it isn't saved,
//! so a message shows its saved mark and its menu offers "Remove from
//! saved" rather than "Save for later" (which would reopen a done one).
//!
//! - **Known or not** ([`SavedMark`]): a message nothing has covered
//!   since signing in (or since the last catch-up) is
//!   [`SavedMark::Unknown`], never "not saved". The UI asks first for
//!   those: it offers neither "Save for later" nor "Remove from saved"
//!   until something covers the message.
//! - **Pages say it whole** for their messages: a page of history
//!   (`History.saved`) or a resync's delta (`ChannelDelta.saved`) names
//!   which of its messages are saved; the rest of them aren't.
//! - **A resync says it for whole channels** (`ChannelDeltas.saved`): every
//!   saved item in each open channel, so every message held of it is
//!   known (listed: saved; else, or deleted: not).
//! - **Live, new messages aren't saved**: one first seen pushed was just
//!   posted, and a save of it later is pushed too.
//! - **Saves keep it**: yours answered, `messaging.saved_updated` from
//!   another device or a reminder going off (unsaved: known not saved),
//!   and the saved list's pages (listed: saved as listed).
//! - **Forgotten, so unknown**: what a saved list's first page no longer
//!   lists (unsaved, done, or further down: can't tell), and everything
//!   when a connection catches up instead of resuming (saves made
//!   meanwhile elsewhere weren't pushed here); the catch-up's resync then
//!   covers the open channels again.
//! - **Kept with the windows** (O5) only while every message of a window
//!   is known ([`SavedMarks::known_among`]): a window kept with an unknown
//!   one brings no marks back, so nothing reads as "not saved" by
//!   mistake. Which channels' marks changed is kept for that
//!   ([`SavedMarks::take_changed`]).

use std::collections::{BTreeSet, HashMap};

use kizuna_client_core::backend::{
    ChannelId, ChatMessage, MessageId, MessageKind, SavedEntry, SavedItem, SavedUpdate,
};

/// Whether a message is saved, as far as this device knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedMark<'a> {
    /// Saved (done if its `done_at_ms` is set): offer "Remove from
    /// saved", and "Mark as not done" for a done one.
    Saved(&'a SavedItem),
    /// Not saved: offer "Save for later".
    NotSaved,
    /// Nothing has said since signing in or the last catch-up: ask first
    /// (offer neither until something covers it).
    Unknown,
}

impl SavedMark<'_> {
    /// Saved, done or not.
    #[must_use]
    pub fn is_saved(self) -> bool {
        matches!(self, Self::Saved(_))
    }

    /// Known either way.
    #[must_use]
    pub fn is_known(self) -> bool {
        !matches!(self, Self::Unknown)
    }
}

/// Each message learnt about: its channel, and its saved item or `None`
/// (not saved).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedMarks {
    marks: HashMap<MessageId, (ChannelId, Option<SavedItem>)>,
    /// The channels whose marks changed since last taken.
    changed: BTreeSet<ChannelId>,
}

impl SavedMarks {
    /// Whether `message` is saved, as far as this device knows.
    #[must_use]
    pub fn get(&self, message: MessageId) -> SavedMark<'_> {
        match self.marks.get(&message) {
            Some((_, Some(item))) => SavedMark::Saved(item),
            Some((_, None)) => SavedMark::NotSaved,
            None => SavedMark::Unknown,
        }
    }

    /// The saved items known, in no order.
    pub fn saved(&self) -> impl Iterator<Item = &SavedItem> {
        self.marks.values().filter_map(|(_, item)| item.as_ref())
    }

    /// The saved items among `messages`, if every one of them is known
    /// (a window kept on this device); `None` if any isn't.
    #[must_use]
    pub fn known_among<'a>(
        &self,
        messages: impl IntoIterator<Item = &'a ChatMessage>,
    ) -> Option<Vec<SavedItem>> {
        let mut saved = Vec::new();
        for m in messages {
            if let (_, Some(item)) = self.marks.get(&m.id)? {
                saved.push(item.clone());
            }
        }
        Some(saved)
    }

    /// The channels whose marks changed since last asked.
    pub fn take_changed(&mut self) -> BTreeSet<ChannelId> {
        std::mem::take(&mut self.changed)
    }

    /// A page of `messages` came saying which of them are `saved`; true if
    /// any mark changed.
    pub(crate) fn paged<'a>(
        &mut self,
        messages: impl IntoIterator<Item = &'a ChatMessage>,
        saved: &[SavedItem],
    ) -> bool {
        messages.into_iter().fold(false, |changed, m| {
            let now = saved.iter().find(|s| s.message == m.id).cloned();
            self.put(m.id, m.channel_id, now) | changed
        })
    }

    /// Every saved item in `channel` came (a resync's): each of `held`
    /// (the messages of it this device holds) is known, saved if listed
    /// and not deleted, and every item listed is saved; true if any mark
    /// changed.
    pub(crate) fn whole<'a>(
        &mut self,
        channel: ChannelId,
        held: impl IntoIterator<Item = &'a ChatMessage>,
        items: &[SavedItem],
    ) -> bool {
        let mut changed = false;
        let mut deleted = Vec::new();
        for m in held.into_iter().filter(|m| m.channel_id == channel) {
            if matches!(m.kind, MessageKind::Deleted) {
                deleted.push(m.id);
                changed |= self.put(m.id, channel, None);
            } else {
                let now = items.iter().find(|s| s.message == m.id).cloned();
                changed |= self.put(m.id, channel, now);
            }
        }
        for item in items.iter().filter(|i| !deleted.contains(&i.message)) {
            changed |= self.put(item.message, channel, Some(item.clone()));
        }
        changed
    }

    /// `message` was just posted (pushed live): not saved, unless
    /// something said otherwise already; true if it was unknown.
    pub(crate) fn posted(&mut self, message: &ChatMessage) -> bool {
        if self.marks.contains_key(&message.id) {
            return false;
        }
        self.put(message.id, message.channel_id, None)
    }

    /// One saved item now (yours answered, or pushed); true if it changed.
    pub(crate) fn updated(&mut self, update: &SavedUpdate) -> bool {
        let item = &update.item;
        let now = (!update.removed).then(|| item.clone());
        self.put(item.message, item.channel, now)
    }

    /// The saved list's page: each listed is saved as listed.
    pub(crate) fn listed(&mut self, entries: &[SavedEntry]) -> bool {
        entries.iter().fold(false, |changed, e| {
            let item = &e.item;
            self.put(item.message, item.channel, Some(item.clone())) | changed
        })
    }

    /// `messages` aren't known any more; true if any was.
    pub(crate) fn forget(&mut self, messages: impl IntoIterator<Item = MessageId>) -> bool {
        let mut changed = false;
        for m in messages {
            if let Some((channel, _)) = self.marks.remove(&m) {
                self.changed.insert(channel);
                changed = true;
            }
        }
        changed
    }

    /// Nothing is known any more; true if anything was.
    pub(crate) fn forget_all(&mut self) -> bool {
        let had = !self.marks.is_empty();
        self.changed
            .extend(self.marks.drain().map(|(_, (channel, _))| channel));
        had
    }

    fn put(&mut self, message: MessageId, channel: ChannelId, now: Option<SavedItem>) -> bool {
        if self.marks.get(&message).map(|(_, item)| item) == Some(&now) {
            return false;
        }
        self.marks.insert(message, (channel, now));
        self.changed.insert(channel);
        true
    }
}

#[cfg(test)]
mod tests;
