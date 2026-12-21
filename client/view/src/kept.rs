//! Results kept while a new search is on its way (docs/04 §7.2.1 `delay-search`, the kit's
//! `Debounce`): when the words change, the pages for the new words start empty, and until
//! their first page comes (or fails) the pages shown before stay on screen, so a list never
//! turns into a skeleton between keystrokes. The members page, the people pickers and Discover
//! keep their pages in one of these.

/// Pages of results that say whether their first page came or failed.
pub trait Answered {
    /// Its first page came.
    fn loaded(&self) -> bool;
    /// Its first page failed.
    fn failed(&self) -> bool;
}

impl Answered for crate::people::MemberPages {
    fn loaded(&self) -> bool {
        Self::loaded(self)
    }
    fn failed(&self) -> bool {
        Self::failed(self)
    }
}

impl Answered for crate::admin::discover::DiscoverPages {
    fn loaded(&self) -> bool {
        Self::loaded(self)
    }
    fn failed(&self) -> bool {
        Self::failed(self)
    }
}

/// The pages for the words typed now, and the ones shown before while those are on their way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept<P> {
    /// The pages for the words typed now (the first may still be on its way).
    pub now: P,
    before: Option<P>,
}

impl<P: Answered> Kept<P> {
    #[must_use]
    pub const fn new(pages: P) -> Self {
        Self {
            now: pages,
            before: None,
        }
    }

    /// The pages to show: the new search's once its first page came (or failed), until then
    /// the ones shown before.
    #[must_use]
    pub fn shown(&self) -> &P {
        match &self.before {
            Some(before) if !self.now.loaded() && !self.now.failed() => before,
            _ => &self.now,
        }
    }

    /// A new search: `pages` start, and what was shown stays until they come (if it had come
    /// itself; an unanswered search keeps what it kept).
    pub fn start(&mut self, pages: P) {
        let old = std::mem::replace(&mut self.now, pages);
        if old.loaded() {
            self.before = Some(old);
        }
    }

    /// The new search answered (a page came or failed): what was kept goes.
    pub fn answered(&mut self) {
        if self.now.loaded() || self.now.failed() {
            self.before = None;
        }
    }

    /// The pages kept from before, while they show (someone left: off them too).
    pub fn before_mut(&mut self) -> Option<&mut P> {
        self.before.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Pages {
        words: &'static str,
        loaded: bool,
        failed: bool,
    }

    impl Answered for Pages {
        fn loaded(&self) -> bool {
            self.loaded
        }
        fn failed(&self) -> bool {
            self.failed
        }
    }

    fn pages(words: &'static str, loaded: bool) -> Pages {
        Pages {
            words,
            loaded,
            failed: false,
        }
    }

    #[test]
    fn the_old_results_stay_until_the_new_ones_come() {
        let mut kept = Kept::new(pages("", true));
        kept.start(pages("ad", false));
        assert_eq!(kept.shown().words, "", "kept while on its way");
        // Typed on before it came: still the ones that had come.
        kept.start(pages("ada", false));
        assert_eq!(kept.shown().words, "");
        kept.now.loaded = true;
        kept.answered();
        assert_eq!(kept.shown().words, "ada");
        assert!(kept.before_mut().is_none(), "dropped once answered");
    }

    #[test]
    fn a_failed_search_shows_its_failure() {
        let mut kept = Kept::new(pages("", true));
        kept.start(pages("x", false));
        kept.now.failed = true;
        kept.answered();
        assert_eq!(kept.shown().words, "x");
    }
}
