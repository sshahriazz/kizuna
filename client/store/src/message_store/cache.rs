//! What the app keeps of the windows between runs (O5): each recently
//! opened channel's newest page, as a [`History`] page, and the order they
//! were opened in. The engine writes them to the local store and hands
//! them back at launch ([`Messages::restore`]); the next catch-up brings
//! each window current from where its page ends (the resync's cursor is
//! the window's run, as for any loaded window). A channel the person can
//! no longer see leaves the windows and the opened
//! ([`Messages::forget_channels`]), so it isn't kept either.

use std::collections::BTreeSet;

use kizuna_client_core::backend::{ChannelId, ChatMessage, History, MessageId, messages};

use super::{Messages, Page, RECENT};

/// The most messages kept of a window: its newest page.
const PAGE: usize = messages::HISTORY_PAGE_MAX as usize;

impl Messages {
    /// The channels opened, most recent first (the first is open): what
    /// [`Messages::restore`] takes back.
    #[must_use]
    pub fn opened_channels(&self) -> &[ChannelId] {
        &self.opened
    }

    /// `channel`'s window as a page to keep: its newest messages without a
    /// gap (at most a page), the originals their replies quote and the
    /// threads under them. `None` unless the window is loaded and reaches
    /// the newest message (scrolled back, what was kept before stays).
    #[must_use]
    pub fn snapshot(&self, channel: ChannelId) -> Option<History> {
        let w = self
            .windows
            .get(&channel)
            .filter(|w| w.loaded && w.at_latest)?;
        let run: Vec<&ChatMessage> = w.messages.iter().filter(|m| m.seq <= w.hi).collect();
        let from = run.len().saturating_sub(PAGE);
        let page: Vec<ChatMessage> = run.iter().skip(from).map(|m| (*m).clone()).collect();
        let ids: BTreeSet<MessageId> = page.iter().map(|m| m.id).collect();
        let mut quoted: Vec<ChatMessage> = Vec::new();
        for original in page.iter().filter_map(|m| m.reply_to) {
            if ids.contains(&original) || quoted.iter().any(|q| q.id == original) {
                continue;
            }
            let found = w
                .messages
                .iter()
                .find(|m| m.id == original)
                .or_else(|| self.quoted.get(&original));
            if let Some(found) = found {
                quoted.push(found.clone());
            }
        }
        let threads = page
            .iter()
            .filter(|m| m.thread.is_some())
            .filter_map(|m| self.threads.get(&m.id).cloned())
            .collect();
        Some(History {
            more_before: w.more_before || from > 0,
            more_after: false,
            last_seq: w.hi,
            messages: page,
            quoted,
            threads,
            saved: Vec::new(),
            followed: Vec::new(),
        })
    }

    /// What an earlier run kept: the channels opened, most recent first
    /// (the first open), and the newest page of each that had one. Only
    /// into a store with nothing opened yet; the channels whose window it
    /// filled (each loaded and at the newest, its run ending where the
    /// page did).
    pub fn restore(
        &mut self,
        opened: &[ChannelId],
        pages: Vec<(ChannelId, History)>,
    ) -> Vec<ChannelId> {
        if !self.opened.is_empty() {
            return Vec::new();
        }
        for channel in opened {
            if !self.opened.contains(channel) && self.opened.len() <= RECENT {
                self.opened.push(*channel);
            }
        }
        let mut filled = Vec::new();
        for (channel, page) in pages {
            if !self.opened.contains(&channel) || self.windows.contains_key(&channel) {
                continue;
            }
            let w = self.windows.entry(channel).or_default();
            w.take(Page::Latest, &page);
            self.authors
                .extend(page.messages.iter().flat_map(ChatMessage::people));
            self.keep_context(&page);
            filled.push(channel);
        }
        // Opened with no page kept: their newest is wanted, as on opening.
        for channel in self.opened.clone() {
            if !self.windows.contains_key(&channel) {
                self.windows.entry(channel).or_default();
                self.want_latest(channel);
            }
        }
        filled
    }

    /// Channels the person can no longer see (refused, archived, their
    /// workspace gone): their windows and places among the opened go (so
    /// what was kept of them goes too), each marked changed. True if any
    /// did.
    pub fn forget_channels(&mut self, gone: &[ChannelId]) -> bool {
        let mut dropped: BTreeSet<ChannelId> = self
            .windows
            .keys()
            .filter(|c| gone.contains(c))
            .copied()
            .collect();
        dropped.extend(self.opened.iter().filter(|c| gone.contains(c)));
        if dropped.is_empty() {
            return false;
        }
        self.opened.retain(|c| !dropped.contains(c));
        self.windows.retain(|c, _| !dropped.contains(c));
        self.filled_to.retain(|c, _| !dropped.contains(c));
        self.wanted_pages.retain(|(c, _)| !dropped.contains(c));
        for channel in dropped {
            self.mark_changed(channel);
        }
        true
    }
}
