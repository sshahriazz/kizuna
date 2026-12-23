//! What the person searched for lately (docs/04 §9.9 "Search overlay"):
//! the search overlay offers them again while its field is empty. This
//! device's alone: never sent to the server, kept with the person's
//! snapshots, and gone when they sign out.

use kizuna_client_core::backend::messaging::limits::SEARCH_QUERY_MAX;

/// How many are kept: the newest; the oldest goes for a new one.
pub const RECENT_SEARCHES_MAX: usize = 8;

/// The recent searches, newest first, each once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecentSearches {
    list: Vec<String>,
}

impl RecentSearches {
    /// Newest first.
    #[must_use]
    pub fn list(&self) -> &[String] {
        &self.list
    }

    /// The person searched for `words`: they are the newest now (moved up
    /// if they were among them, whatever their case). True if that changed
    /// the list; nothing, or words longer than a search may be, don't.
    pub fn remember(&mut self, words: &str) -> bool {
        let Some(words) = kept(words) else {
            return false;
        };
        if self.list.first().is_some_and(|w| w == words) {
            return false;
        }
        let lower = words.to_lowercase();
        self.list.retain(|w| w.to_lowercase() != lower);
        self.list.insert(0, words.to_owned());
        self.list.truncate(RECENT_SEARCHES_MAX);
        true
    }

    /// What an earlier run kept, if nothing has been searched in this one;
    /// true if taken. What couldn't have been searched is left out.
    pub fn restore(&mut self, kept_list: Vec<String>) -> bool {
        if !self.list.is_empty() {
            return false;
        }
        for words in kept_list.iter().rev() {
            self.remember(words);
        }
        !self.list.is_empty()
    }

    /// Someone else, or nobody, is signed in; true if any were known.
    pub fn clear(&mut self) -> bool {
        !std::mem::take(&mut self.list).is_empty()
    }
}

/// `words` as kept, if a search can say them.
fn kept(words: &str) -> Option<&str> {
    let words = words.trim();
    (!words.is_empty() && words.chars().count() <= SEARCH_QUERY_MAX).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_come_first_each_once_and_only_so_many() {
        let mut recent = RecentSearches::default();
        assert!(recent.remember(" rail spacing "));
        assert!(!recent.remember("rail spacing"), "the newest already");
        assert!(recent.remember("has:file"));
        assert!(recent.remember("Rail Spacing"));
        assert_eq!(recent.list(), ["Rail Spacing", "has:file"]);
        for n in 0..2 * RECENT_SEARCHES_MAX {
            assert!(recent.remember(&format!("search {n}")));
        }
        assert_eq!(recent.list().len(), RECENT_SEARCHES_MAX);
        assert_eq!(recent.list()[0], "search 15");
        assert!(!recent.remember("   "));
        assert!(!recent.remember(&"x".repeat(SEARCH_QUERY_MAX + 1)));
        assert!(recent.clear());
        assert!(!recent.clear());
    }

    #[test]
    fn what_was_kept_comes_back_in_order_unless_something_was_searched() {
        let mut recent = RecentSearches::default();
        let kept = || vec!["b".to_owned(), String::new(), "a".to_owned()];
        assert!(recent.restore(kept()));
        assert_eq!(recent.list(), ["b", "a"]);
        assert!(!recent.restore(vec!["c".to_owned()]));
        assert!(!RecentSearches::default().restore(Vec::new()));
    }
}
