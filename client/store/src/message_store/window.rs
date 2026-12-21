//! A channel's [`Window`]: its loaded run of messages and where that sits
//! in the channel's history, and how each kind of page changes it.

use kizuna_client_core::backend::{ChatMessage, CommandId, History};

use super::{KEEP, Page};

/// A channel's loaded messages and where they sit in its history.
#[derive(Debug, Default, Clone)]
pub struct Window {
    /// By `seq`, each once.
    pub(super) messages: Vec<ChatMessage>,
    /// The newest page has arrived once.
    pub(super) loaded: bool,
    /// There are older messages than the first here.
    pub(super) more_before: bool,
    /// The window reaches the newest message: pushed ones append.
    pub(super) at_latest: bool,
    /// Every message from the first here up to this seq is here.
    pub(super) hi: u64,
    /// The channel's newest seq, as last heard.
    pub(super) last_seq: u64,
    pub(super) older: Option<CommandId>,
    /// The newest page, or the page below, on its way.
    pub(super) newer: Option<CommandId>,
    /// The page around a message on its way (a jump, S15): the newest
    /// page arriving meanwhile no longer fits.
    pub(super) around: Option<CommandId>,
    pub(super) error: Option<(Page, String)>,
    /// Messages pushed while away from the newest.
    pub(super) unseen: usize,
}

impl Window {
    /// The loaded messages, oldest first.
    #[must_use]
    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    /// The newest page has arrived (until then, the list is loading).
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Older messages than the first loaded exist (false: the first here
    /// is the channel's first).
    #[must_use]
    pub fn more_before(&self) -> bool {
        self.more_before
    }

    /// The window reaches the channel's newest message.
    #[must_use]
    pub fn at_latest(&self) -> bool {
        self.at_latest
    }

    /// The channel's newest seq as last heard (0: no messages yet).
    #[must_use]
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    /// An older page is on its way.
    #[must_use]
    pub fn loading_older(&self) -> bool {
        self.older.is_some()
    }

    /// The newest page, or a newer one, is on its way.
    #[must_use]
    pub fn loading_newer(&self) -> bool {
        self.newer.is_some()
    }

    /// The page around a message is on its way (a jump).
    #[must_use]
    pub fn jumping(&self) -> bool {
        self.around.is_some()
    }

    /// The last page that failed, and why (cleared when one arrives).
    #[must_use]
    pub fn error(&self) -> Option<(Page, &str)> {
        self.error.as_ref().map(|(p, why)| (*p, why.as_str()))
    }

    /// Messages pushed while the window was away from the newest.
    #[must_use]
    pub fn unseen(&self) -> usize {
        self.unseen
    }

    pub(super) fn first_seq(&self) -> u64 {
        self.messages.first().map_or(0, |m| m.seq)
    }

    /// Adds `m` in its place; false if it is here already.
    pub(super) fn insert(&mut self, m: ChatMessage) -> bool {
        if self.messages.iter().any(|have| have.id == m.id) {
            return false;
        }
        let at = self
            .messages
            .partition_point(|have| (have.seq, have.id) < (m.seq, m.id));
        self.messages.insert(at, m);
        true
    }

    /// Moves `hi` on over the messages that follow it without a gap.
    pub(super) fn absorb(&mut self) {
        let from = self.messages.partition_point(|m| m.seq <= self.hi);
        for m in self.messages.iter().skip(from) {
            if m.seq == self.hi + 1 {
                self.hi = m.seq;
            } else {
                break;
            }
        }
    }

    /// A change (an edit, a reaction, a pin…) took `seq` (C22): no message
    /// will come there, so one right after the run doesn't leave a gap.
    pub(super) fn covered(&mut self, seq: u64) {
        self.last_seq = self.last_seq.max(seq);
        if self.loaded && seq == self.hi + 1 {
            self.hi = seq;
            self.absorb();
        }
    }

    /// Wants the page after `hi`: at the newest, but behind the channel.
    pub(super) fn behind(&self) -> bool {
        self.loaded && self.at_latest && self.newer.is_none() && self.last_seq > self.hi
    }

    /// Takes in a page of the kind asked for.
    pub(super) fn take(&mut self, page: Page, history: &History) {
        match page {
            // Around a message: the window is that page, as the newest is.
            Page::Latest | Page::Around(_) | Page::AroundSeq(_) => self.latest(history),
            Page::Older => self.older(history),
            Page::Newer => self.newer(history),
        }
    }

    /// The newest page (or the page around a message): the window is that
    /// page, and whatever arrived live since it was read when it reaches
    /// the newest; when it doesn't (a jump's page with more after it),
    /// what arrived live is counted as unseen, below the window.
    fn latest(&mut self, page: &History) {
        let unseen = if self.loaded && !self.at_latest {
            self.unseen
        } else {
            0
        };
        let live: Vec<ChatMessage> = if self.loaded && !self.at_latest {
            Vec::new()
        } else {
            std::mem::take(&mut self.messages)
                .into_iter()
                .filter(|m| m.seq > page.last_seq)
                .collect()
        };
        self.messages.clear();
        let (live, unseen) = if page.more_after {
            (Vec::new(), unseen + live.len())
        } else {
            (live, 0)
        };
        for m in page.messages.iter().cloned().chain(live) {
            self.insert(m);
        }
        self.loaded = true;
        self.more_before = page.more_before;
        self.at_latest = !page.more_after;
        self.hi = page
            .messages
            .last()
            .map_or(page.last_seq, |m| m.seq)
            .max(if page.more_after { 0 } else { page.last_seq });
        self.last_seq = self.last_seq.max(page.last_seq);
        self.unseen = unseen;
        self.absorb();
    }

    /// The page above: prepended; past [`KEEP`], the newest end is
    /// dropped.
    fn older(&mut self, page: &History) {
        for m in &page.messages {
            self.insert(m.clone());
        }
        self.more_before = page.more_before && !page.messages.is_empty();
        if self.messages.len() > KEEP {
            self.messages.truncate(KEEP);
            self.hi = self.messages.last().map_or(0, |m| m.seq);
            self.at_latest = false;
        }
    }

    /// The page below: appended; reaching the newest, live messages append
    /// again; past [`KEEP`], the oldest end is dropped.
    fn newer(&mut self, page: &History) {
        for m in &page.messages {
            self.insert(m.clone());
        }
        let page_hi = page.messages.last().map_or(self.hi, |m| m.seq);
        // Catching up (live messages kept) and nothing after: done.
        let nothing_after = self.at_latest && page.messages.is_empty() && !page.more_after;
        self.last_seq = if nothing_after {
            // The channel is where the page and what arrived say, whatever
            // was heard before; what's still missing won't come this way
            // (resync is 2.4), so catching up ends.
            page.last_seq.max(self.messages.last().map_or(0, |m| m.seq))
        } else {
            self.last_seq.max(page.last_seq)
        };
        if nothing_after {
            self.hi = self.hi.max(self.last_seq);
        }
        if page.more_after {
            self.hi = self.hi.max(page_hi);
        } else {
            self.hi = self.hi.max(page_hi).max(page.last_seq);
            if !self.at_latest {
                // Back at the newest: what came meanwhile was only counted,
                // and is fetched next if the page was read before it.
                self.at_latest = true;
                self.unseen = 0;
                let hi = self.hi;
                self.messages.retain(|m| m.seq <= hi);
            }
            self.absorb();
        }
        if self.messages.len() > KEEP {
            let drop = self.messages.len() - KEEP;
            self.messages.drain(..drop);
            self.more_before = true;
        }
    }
}
