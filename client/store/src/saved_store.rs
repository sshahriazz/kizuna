//! Saved messages (slice 7.5): the person's saved list, open or done
//! (Completed), newest saved first, a page at a time
//! (`messaging.fetch_saved`), its first page again on every signed-in
//! connection once asked for.
//!
//! - Saving, a reminder, done or unsaving (yours answered, or
//!   `messaging.saved_updated` from another device or a reminder going off)
//!   changes the list at once; a message saved that the list hasn't got
//!   makes it stale: its first page is fetched again
//!   ([`Saved::take_stale`]).
//! - Which messages are saved, done ones too, as far as this device has
//!   learnt (G37: the row's saved mark, and the menu's "Remove from
//!   saved" rather than "Save for later" on a done one), are its
//!   [`SavedMarks`], kept apart from the list so a row shows its mark
//!   whichever list shows (docs/04 §9.6 "Marks after the time"): from
//!   pages of history and resyncs, the list's pages, and the same saves.
//!   One not learnt about is unknown, not unsaved ([`Saved::mark`]).
//! - Signing out or in forgets it.

use std::collections::BTreeSet;

use kizuna_client_core::backend::{
    BackendError, ChannelId, ChatMessage, CommandId, History, MessageId, MessagingReply, Push,
    Reply, SavedEntry, SavedItem, SavedQuery, SavedUpdate,
};

use crate::saved_marks::{SavedMark, SavedMarks};

/// The saved list store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// Newest saved first.
    entries: Vec<SavedEntry>,
    /// Which list: the done ones (Completed), or the open ones.
    done: bool,
    loaded: bool,
    more: bool,
    /// The fetch on its way, and whether it asks for the next page.
    fetching: Option<(CommandId, bool)>,
    error: Option<String>,
    /// Asked for: fetched again on every signed-in connection not resumed.
    wanted: bool,
    stale: bool,
    /// Which messages learnt of are saved (open or done), or not.
    marks: SavedMarks,
}

impl Saved {
    /// The saved messages listed, newest saved first.
    #[must_use]
    pub fn entries(&self) -> &[SavedEntry] {
        &self.entries
    }

    /// Message `id` is saved, as far as this device knows (unknown reads
    /// as not saved: for a row's mark only, never for offering "Save for
    /// later"; see [`Saved::mark`]).
    #[must_use]
    pub fn is_saved(&self, id: MessageId) -> bool {
        self.marks.get(id).is_saved()
    }

    /// The done ones are listed (Completed), not the open ones.
    #[must_use]
    pub fn done(&self) -> bool {
        self.done
    }

    #[must_use]
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    #[must_use]
    pub fn fetching(&self) -> bool {
        self.fetching.is_some()
    }

    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    #[must_use]
    pub fn wanted(&self) -> bool {
        self.wanted
    }

    /// Whether `message` is saved (G37): its saved item, done or not;
    /// known not saved; or unknown (no page of it since signing in or the
    /// last catch-up: ask first, offering neither "Save for later" nor
    /// "Remove from saved").
    #[must_use]
    pub fn mark(&self, message: MessageId) -> SavedMark<'_> {
        self.marks.get(message)
    }

    /// Which messages learnt of are saved.
    #[must_use]
    pub fn marks(&self) -> &SavedMarks {
        &self.marks
    }

    /// The list's first page.
    #[must_use]
    pub fn first_page(&self) -> SavedQuery {
        SavedQuery {
            done: self.done,
            ..SavedQuery::default()
        }
    }

    /// The next page's query, when there is more.
    #[must_use]
    pub fn next_page(&self) -> Option<SavedQuery> {
        let last = self.entries.last().filter(|_| self.more)?;
        Some(SavedQuery {
            before: Some((last.item.saved_at_ms, last.item.message)),
            ..self.first_page()
        })
    }

    /// Fetch `id` went for `query`; true if loading starts to show. A
    /// first page of the other list starts over.
    pub fn asked(&mut self, id: CommandId, query: &SavedQuery) -> bool {
        self.wanted = true;
        let next = query.before.is_some();
        if !next && query.done != self.done {
            self.done = query.done;
            self.entries.clear();
            self.loaded = false;
            self.more = false;
        }
        self.fetching.replace((id, next)).is_none()
    }

    /// A saved message the list hasn't got came (once): the caller
    /// fetches its first page again.
    pub fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    /// Forgets it (signed out, or someone else signed in).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A connection caught up instead of resuming: saves made meanwhile
    /// elsewhere weren't pushed here, so every mark is unknown until the
    /// catch-up's deltas, pages or list cover it again; true if any was
    /// known.
    pub fn caught_up(&mut self) -> bool {
        self.marks.forget_all()
    }

    /// The windows kept on this device came back (O5): each page kept
    /// with every mark known gives them back as kept (pass only those;
    /// one kept without is left unknown); true if any changed.
    pub fn restored<'a>(&mut self, pages: impl IntoIterator<Item = &'a History>) -> bool {
        pages.into_iter().fold(false, |changed, page| {
            self.marks.paged(&page.messages, &page.saved) | changed
        })
    }

    /// A resync listed every saved item in `channel` (`ChannelDeltas.saved`):
    /// each of `held`, the messages of it this device holds, is known;
    /// true if any mark changed.
    pub fn whole<'a>(
        &mut self,
        channel: ChannelId,
        held: impl IntoIterator<Item = &'a ChatMessage>,
        items: &[SavedItem],
    ) -> bool {
        self.marks.whole(channel, held, items)
    }

    /// The channels whose marks changed since last asked (their kept
    /// windows are written again).
    pub fn take_changed_marks(&mut self) -> BTreeSet<ChannelId> {
        self.marks.take_changed()
    }

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        // Pages of messages: only which of them are saved.
        match result {
            Ok(Reply::Messaging(MessagingReply::History(page))) => {
                return self.marks.paged(&page.messages, &page.saved);
            }
            Ok(Reply::Messaging(MessagingReply::Deltas(deltas))) => {
                return deltas.channels.iter().fold(false, |changed, d| {
                    self.marks
                        .paged(d.messages.iter().chain(&d.updated), &d.saved)
                        | changed
                });
            }
            _ => {}
        }
        // Only its own fetch's answer (which always changes it: no longer
        // fetching) and a save answered are the list's.
        let Some((_, next)) = self.fetching.filter(|(f, _)| *f == id) else {
            return match result {
                Ok(Reply::Messaging(MessagingReply::Saved(update))) => self.updated(update),
                _ => false,
            };
        };
        self.fetching = None;
        match result {
            Ok(Reply::Messaging(MessagingReply::SavedPage(page))) => {
                if !next {
                    // Those it no longer lists may be unsaved, done or
                    // further down: unknown.
                    let gone: Vec<MessageId> = self
                        .entries
                        .drain(..)
                        .map(|e| e.item.message)
                        .filter(|m| !page.entries.iter().any(|e| e.item.message == *m))
                        .collect();
                    self.marks.forget(gone);
                }
                for entry in &page.entries {
                    self.entries
                        .retain(|e| e.item.message != entry.item.message);
                    self.entries.push(entry.clone());
                }
                self.marks.listed(&page.entries);
                self.more = page.more;
                self.loaded = true;
                self.error = None;
            }
            Ok(_) => self.error = Some(BackendError::NotUnderstood.message().to_owned()),
            Err(e) => self.error = Some(e.message().to_owned()),
        }
        true
    }

    /// Something the server pushed; true if it changed the list or a mark.
    pub fn pushed(&mut self, push: &Push) -> bool {
        match push {
            Push::SavedUpdated(update) => self.updated(update),
            // Just posted: not saved (a save of it later is pushed too).
            Push::MessagePosted(message, _) => self.marks.posted(message),
            _ => false,
        }
    }

    /// One saved item now: its mark kept; off the list if unsaved or now
    /// in the other one, changed in place if listed, else the list is
    /// stale; true if the list or the mark changed.
    fn updated(&mut self, update: &SavedUpdate) -> bool {
        let marked = self.marks.updated(update);
        self.listed(update) | marked
    }

    /// [`Self::updated`] for the list alone.
    fn listed(&mut self, update: &SavedUpdate) -> bool {
        let item = &update.item;
        let at = self
            .entries
            .iter()
            .position(|e| e.item.message == item.message);
        let here = !update.removed && item.done_at_ms.is_some() == self.done;
        match (at, here) {
            (Some(at), true) => match self.entries.get_mut(at) {
                Some(entry) if entry.item != *item => {
                    entry.item = item.clone();
                    true
                }
                _ => false,
            },
            (Some(at), false) => {
                self.entries.remove(at);
                true
            }
            (None, true) => {
                self.stale |= self.wanted;
                false
            }
            (None, false) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{ChatMessage, MessageKind, SavedItem, SavedPage};

    use super::*;
    use crate::test_id as id;

    fn item(name: &str, saved_at_ms: i64) -> SavedItem {
        SavedItem {
            channel: id("general"),
            message: id(name),
            remind_at_ms: None,
            reminded_at_ms: None,
            done_at_ms: None,
            saved_at_ms,
        }
    }

    fn entry(name: &str, saved_at_ms: i64) -> SavedEntry {
        SavedEntry {
            item: item(name, saved_at_ms),
            message: Some(ChatMessage::new(
                id("general"),
                id(name),
                1,
                id("mei"),
                MessageKind::Text(name.into()),
                1,
            )),
        }
    }

    fn update(item: SavedItem, removed: bool) -> Push {
        Push::SavedUpdated(SavedUpdate {
            item,
            removed,
            reminder: false,
        })
    }

    fn listed(s: &Saved) -> Vec<MessageId> {
        s.entries().iter().map(|e| e.item.message).collect()
    }

    #[test]
    fn the_list_pages_and_follows_saves_from_anywhere() {
        let mut s = Saved::default();
        assert!(s.asked(1, &s.first_page()));
        let page = |entries, more| {
            Ok(Reply::Messaging(MessagingReply::SavedPage(SavedPage {
                entries,
                more,
            })))
        };
        assert!(s.replied(1, &page(vec![entry("b", 2)], true)));
        let next = s.next_page().expect("more");
        assert_eq!(next.before, Some((2, id("b"))));
        s.asked(2, &next);
        s.replied(2, &page(vec![entry("a", 1)], false));
        assert_eq!(listed(&s), [id("b"), id("a")]);
        assert!(s.next_page().is_none());

        // Done elsewhere: off the open list; a new one: fetched again.
        let mut done = item("a", 1);
        done.done_at_ms = Some(5);
        assert!(s.pushed(&update(done, false)));
        assert_eq!(listed(&s), [id("b")]);
        // Not listed, but now known as saved (its row's mark): a change.
        assert!(s.pushed(&update(item("c", 6), false)));
        assert!(s.take_stale());
        assert_eq!(listed(&s), [id("b")]);
        assert!(s.pushed(&update(item("b", 2), true)));
        assert!(s.entries().is_empty());
        // Saved, as learnt from pages and updates, whichever list shows.
        assert!(s.is_saved(id("a")) && s.is_saved(id("c")));
        assert!(!s.is_saved(id("b")) && !s.is_saved(id("z")));
        assert!(!s.pushed(&update(item("c", 6), false)), "nothing new");

        // The Completed list starts over.
        let completed = SavedQuery {
            done: true,
            ..SavedQuery::default()
        };
        s.asked(3, &completed);
        assert!(s.done() && !s.loaded());
    }

    /// G37: a page of history says which of its messages are saved, done
    /// ones too, whatever list is loaded; saves from anywhere keep it.
    #[test]
    fn pages_mark_the_saved_messages_done_ones_too() {
        let mut s = Saved::default();
        let mut done = item("done", 1);
        done.done_at_ms = Some(3);
        let page = History {
            messages: vec![
                entry("done", 1).message.expect("message"),
                entry("other", 2).message.expect("message"),
            ],
            saved: vec![done],
            ..History::default()
        };
        assert!(s.replied(7, &Ok(Reply::Messaging(MessagingReply::History(page)))));
        assert!(matches!(s.mark(id("done")), SavedMark::Saved(i) if i.done_at_ms == Some(3)));
        assert_eq!(s.mark(id("other")), SavedMark::NotSaved);
        assert_eq!(s.mark(id("never paged")), SavedMark::Unknown);
        assert!(s.entries().is_empty() && !s.loaded(), "the list is its own");

        // Saved on another device: marked; unsaved: known not saved.
        assert!(s.pushed(&update(item("other", 4), false)));
        assert!(s.mark(id("other")).is_saved());
        assert!(s.pushed(&update(item("done", 1), true)));
        assert_eq!(s.mark(id("done")), SavedMark::NotSaved);

        // A catch-up instead of a resume: unknown until covered again.
        assert!(s.caught_up());
        assert_eq!(s.mark(id("other")), SavedMark::Unknown);
        assert!(!s.is_saved(id("other")));
        assert!(!s.caught_up());
    }

    /// A first page of the list again: what it no longer lists is
    /// unknown (unsaved, done or further down); a next page drops nothing.
    #[test]
    fn a_first_page_again_forgets_the_marks_it_no_longer_lists() {
        let mut s = Saved::default();
        let page = |entries, more| {
            Ok(Reply::Messaging(MessagingReply::SavedPage(SavedPage {
                entries,
                more,
            })))
        };
        s.asked(1, &s.first_page());
        s.replied(1, &page(vec![entry("b", 2)], true));
        let next = s.next_page().expect("more");
        s.asked(2, &next);
        s.replied(2, &page(vec![entry("a", 1)], false));
        assert!(s.mark(id("a")).is_saved() && s.mark(id("b")).is_saved());

        s.asked(3, &s.first_page());
        assert!(s.replied(3, &page(vec![entry("c", 3), entry("b", 2)], true)));
        assert_eq!(listed(&s), [id("c"), id("b")]);
        assert_eq!(s.mark(id("a")), SavedMark::Unknown, "no longer listed");
        assert!(s.mark(id("b")).is_saved() && s.mark(id("c")).is_saved());

        // A next page keeps what came before.
        let next = s.next_page().expect("more");
        s.asked(4, &next);
        s.replied(4, &page(vec![entry("a", 1)], false));
        assert!(s.mark(id("a")).is_saved() && s.mark(id("c")).is_saved());
    }

    /// The windows kept on this device bring their marks back.
    #[test]
    fn restored_windows_bring_their_marks() {
        let mut s = Saved::default();
        let page = History {
            messages: vec![
                entry("kept", 1).message.expect("message"),
                entry("plain", 2).message.expect("message"),
            ],
            saved: vec![item("kept", 1)],
            ..History::default()
        };
        assert!(s.restored([&page]));
        assert!(s.mark(id("kept")).is_saved());
        assert_eq!(s.mark(id("plain")), SavedMark::NotSaved);
        assert!(!s.restored([&page]));
    }
}
