//! Which messages you saved (G37): for each message this device has
//! learnt about, its saved item (done ones too) or that it isn't saved,
//! so a message shows its saved mark and its menu offers "Remove from
//! saved" rather than "Save for later" (which would reopen a done one).
//!
//! - **Known or not** ([`SavedMark`]): a message no page has covered
//!   since signing in (or since the last catch-up) is
//!   [`SavedMark::Unknown`], never "not saved". The UI asks first for
//!   those: it offers neither "Save for later" nor "Remove from saved"
//!   until a page of the message comes (opening or scrolling its channel
//!   fetches one), so a done item is never reopened by a guess.
//! - **Pages say it whole** for their messages: a page of history
//!   (`History.saved`) or a resync's delta (`ChannelDelta.saved`) names
//!   which of its messages are saved; the rest of them aren't. A window
//!   kept on this device (O5) keeps its marks with it.
//! - **Saves keep it**: yours answered, `messaging.saved_updated` from
//!   another device or a reminder going off (unsaved: known not saved),
//!   and the saved list's pages (listed: saved as listed).
//! - **Forgotten, so unknown**: what a saved list's first page no longer
//!   lists (unsaved, done, or further down: can't tell), and everything
//!   when a connection catches up instead of resuming (saves made
//!   meanwhile elsewhere weren't pushed here); the catch-up's deltas and
//!   pages then cover what they bring.

use std::collections::HashMap;

use kizuna_client_core::backend::{ChatMessage, MessageId, SavedEntry, SavedItem, SavedUpdate};

/// Whether a message is saved, as far as this device knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedMark<'a> {
    /// Saved (done if its `done_at_ms` is set): offer "Remove from
    /// saved", and "Mark as not done" for a done one.
    Saved(&'a SavedItem),
    /// Not saved: offer "Save for later".
    NotSaved,
    /// No page has said since signing in or the last catch-up: ask first
    /// (offer neither until a page of it comes).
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

/// Each message learnt about: its saved item, or `None` (not saved).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedMarks {
    marks: HashMap<MessageId, Option<SavedItem>>,
}

impl SavedMarks {
    /// Whether `message` is saved, as far as this device knows.
    #[must_use]
    pub fn get(&self, message: MessageId) -> SavedMark<'_> {
        match self.marks.get(&message) {
            Some(Some(item)) => SavedMark::Saved(item),
            Some(None) => SavedMark::NotSaved,
            None => SavedMark::Unknown,
        }
    }

    /// The saved items known, in no order.
    pub fn saved(&self) -> impl Iterator<Item = &SavedItem> {
        self.marks.values().flatten()
    }

    /// The saved items among `messages` (a window kept on this device).
    #[must_use]
    pub fn among<'a>(&self, messages: impl IntoIterator<Item = &'a ChatMessage>) -> Vec<SavedItem> {
        messages
            .into_iter()
            .filter_map(|m| self.marks.get(&m.id).cloned().flatten())
            .collect()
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
            self.put(m.id, now) | changed
        })
    }

    /// One saved item now (yours answered, or pushed); true if it changed.
    pub(crate) fn updated(&mut self, update: &SavedUpdate) -> bool {
        let now = (!update.removed).then(|| update.item.clone());
        self.put(update.item.message, now)
    }

    /// The saved list's page: each listed is saved as listed.
    pub(crate) fn listed(&mut self, entries: &[SavedEntry]) -> bool {
        entries.iter().fold(false, |changed, e| {
            self.put(e.item.message, Some(e.item.clone())) | changed
        })
    }

    /// `messages` aren't known any more; true if any was.
    pub(crate) fn forget(&mut self, messages: impl IntoIterator<Item = MessageId>) -> bool {
        messages.into_iter().fold(false, |changed, m| {
            self.marks.remove(&m).is_some() | changed
        })
    }

    /// Nothing is known any more; true if anything was.
    pub(crate) fn forget_all(&mut self) -> bool {
        let had = !self.marks.is_empty();
        self.marks.clear();
        had
    }

    fn put(&mut self, message: MessageId, now: Option<SavedItem>) -> bool {
        if self.marks.get(&message) == Some(&now) {
            return false;
        }
        self.marks.insert(message, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::MessageKind;

    use super::*;
    use crate::test_id as id;

    fn message(name: &str) -> ChatMessage {
        ChatMessage::new(
            id("general"),
            id(name),
            1,
            id("mei"),
            MessageKind::Text(name.into()),
            1,
        )
    }

    fn item(name: &str, done_at_ms: Option<i64>) -> SavedItem {
        SavedItem {
            channel: id("general"),
            message: id(name),
            remind_at_ms: None,
            reminded_at_ms: None,
            done_at_ms,
            saved_at_ms: 2,
        }
    }

    #[test]
    fn pages_say_which_are_saved_and_saves_keep_it() {
        let mut marks = SavedMarks::default();
        assert_eq!(marks.get(id("open")), SavedMark::Unknown);
        let page = [message("open"), message("done"), message("not")];
        assert!(marks.paged(&page, &[item("open", None), item("done", Some(5))]));
        let done = marks.get(id("done"));
        assert!(matches!(done, SavedMark::Saved(i) if i.done_at_ms == Some(5)));
        assert!(marks.get(id("open")).is_saved());
        assert_eq!(
            marks.get(id("not")),
            SavedMark::NotSaved,
            "known: not saved"
        );
        assert_eq!(marks.get(id("elsewhere")), SavedMark::Unknown);
        assert!(!marks.paged(&page, &[item("open", None), item("done", Some(5))]));

        // Saved elsewhere, then unsaved (known not saved, not unknown); a
        // later page that no longer has it.
        let saved = SavedUpdate {
            item: item("not", None),
            removed: false,
            reminder: false,
        };
        assert!(marks.updated(&saved));
        assert!(marks.get(id("not")).is_saved());
        assert!(marks.updated(&SavedUpdate {
            removed: true,
            ..saved
        }));
        assert_eq!(marks.get(id("not")), SavedMark::NotSaved);
        assert!(marks.paged(&page[..1], &[]));
        assert_eq!(marks.get(id("open")), SavedMark::NotSaved, "the page says");
        assert!(marks.get(id("done")).is_saved(), "not on that page: kept");
        assert_eq!(marks.saved().count(), 1);
        assert_eq!(marks.among(&page), [item("done", Some(5))]);
    }

    #[test]
    fn forgotten_marks_are_unknown_not_unsaved() {
        let mut marks = SavedMarks::default();
        let page = [message("a"), message("b")];
        marks.paged(&page, &[item("a", Some(1))]);
        assert!(marks.forget([id("a"), id("z")]));
        assert_eq!(marks.get(id("a")), SavedMark::Unknown);
        assert!(!marks.get(id("a")).is_known());
        assert!(!marks.forget([id("a")]), "already unknown");
        assert!(marks.get(id("b")).is_known());
        assert!(marks.forget_all());
        assert_eq!(marks.get(id("b")), SavedMark::Unknown);
        assert!(!marks.forget_all());
    }
}
