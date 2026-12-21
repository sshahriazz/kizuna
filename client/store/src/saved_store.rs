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
//! - Which messages are saved, as far as this device has learnt (a page
//!   listing them, a save or unsave answered or pushed), is kept apart
//!   from the list ([`Saved::is_saved`]), so a message row can show its
//!   saved mark whichever list shows (docs/04 §9.6 "Marks after the
//!   time"). The server sends no saved flag with a message, so one saved
//!   elsewhere and not on a page fetched since signing in shows unmarked.
//! - Signing out or in forgets it.

use std::collections::BTreeMap;

use kizuna_client_core::backend::{
    BackendError, CommandId, MessageId, MessagingReply, Push, Reply, SavedEntry, SavedQuery,
    SavedUpdate,
};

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
    /// Whether each message learnt of is saved (open or done).
    known: BTreeMap<MessageId, bool>,
}

impl Saved {
    /// The saved messages listed, newest saved first.
    #[must_use]
    pub fn entries(&self) -> &[SavedEntry] {
        &self.entries
    }

    /// Message `id` is saved, as far as this device knows.
    #[must_use]
    pub fn is_saved(&self, id: MessageId) -> bool {
        self.known.get(&id).copied().unwrap_or(false)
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

    /// The server's answer to command `id`; true if anything changed.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        let before = self.clone();
        let fetch = self.fetching.filter(|(f, _)| *f == id);
        if fetch.is_some() {
            self.fetching = None;
        }
        match (fetch, result) {
            (Some((_, next)), Ok(Reply::Messaging(MessagingReply::SavedPage(page)))) => {
                if !next {
                    self.entries.clear();
                }
                for entry in &page.entries {
                    self.known.insert(entry.item.message, true);
                    self.entries
                        .retain(|e| e.item.message != entry.item.message);
                    self.entries.push(entry.clone());
                }
                self.more = page.more;
                self.loaded = true;
                self.error = None;
            }
            (Some(_), Ok(_)) => {
                self.error = Some(BackendError::NotUnderstood.message().to_owned());
            }
            (Some(_), Err(e)) => self.error = Some(e.message().to_owned()),
            (None, Ok(Reply::Messaging(MessagingReply::Saved(update)))) => {
                return self.updated(update);
            }
            (None, _) => {}
        }
        *self != before
    }

    /// Something the server pushed; true if it changed the list.
    pub fn pushed(&mut self, push: &Push) -> bool {
        let Push::SavedUpdated(update) = push else {
            return false;
        };
        self.updated(update)
    }

    /// One saved item now: off the list if unsaved or now in the other
    /// one, changed in place if listed, else the list is stale; true if
    /// the list changed.
    fn updated(&mut self, update: &SavedUpdate) -> bool {
        let item = &update.item;
        let learnt = self.known.insert(item.message, !update.removed) != Some(!update.removed);
        learnt | self.listed(update)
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
    use kizuna_client_core::backend::{ChatMessage, MessageId, MessageKind, SavedItem, SavedPage};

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
}
