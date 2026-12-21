//! History pages: which are wanted, each on its way, and each answered (or
//! failed), with the originals its replies quote and the threads under its
//! messages; and resync (2.4, `messaging.fetch_channel_deltas`): what
//! changed in each channel since the app last had it; and, with the same
//! command, the heads of conversations not seen yet (C23).

use std::collections::BTreeSet;

use kizuna_client_core::backend::messaging::limits;
use kizuna_client_core::backend::{
    BackendError, ChannelCursor, ChannelDeltas, ChannelId, ChatMessage, CommandId, History,
    HistoryAnchor, MessagingReply, Reply,
};

use super::{Asked, MessageKey, Messages, Page};

impl Messages {
    /// The pages wanted since last asked, each as the command to send.
    pub fn take_pages(&mut self) -> Vec<(ChannelId, Page, HistoryAnchor)> {
        let wanted = std::mem::take(&mut self.wanted_pages);
        wanted
            .into_iter()
            .filter_map(|(channel, page)| {
                let w = self.windows.get(&channel)?;
                let anchor = match page {
                    Page::Latest => HistoryAnchor::Latest,
                    Page::Older => HistoryAnchor::Before(w.first_seq()),
                    Page::Newer => HistoryAnchor::After(w.hi),
                    Page::Around(message) => HistoryAnchor::AroundId(message),
                    Page::AroundSeq(seq) => HistoryAnchor::AroundSeq(seq),
                };
                Some((channel, page, anchor))
            })
            .collect()
    }

    /// Page `id` of `channel` is on its way.
    pub fn asked_page(&mut self, id: CommandId, channel: ChannelId, page: Page) {
        let Some(w) = self.windows.get_mut(&channel) else {
            return;
        };
        let at = match page {
            Page::Latest | Page::Around(_) | Page::AroundSeq(_) => 0,
            Page::Older => w.first_seq(),
            Page::Newer => w.hi,
        };
        match page {
            Page::Older => w.older = Some(id),
            Page::Latest | Page::Newer => w.newer = Some(id),
            Page::Around(_) | Page::AroundSeq(_) => {
                // The newest page on its way (the channel just opened) is
                // no longer the one waited for.
                let latest = w
                    .newer
                    .and_then(|n| self.asked.get(&n))
                    .is_some_and(|a| a.page == Page::Latest);
                if latest {
                    w.newer = None;
                }
                w.around = Some(id);
            }
        }
        self.asked.insert(id, Asked { channel, page, at });
    }

    /// A page arrived (or failed).
    pub(super) fn paged(
        &mut self,
        id: CommandId,
        asked: &Asked,
        result: &Result<Reply, BackendError>,
    ) {
        let Some(w) = self.windows.get_mut(&asked.channel) else {
            return;
        };
        let slot = match asked.page {
            Page::Older => &mut w.older,
            Page::Latest | Page::Newer => &mut w.newer,
            Page::Around(_) | Page::AroundSeq(_) => &mut w.around,
        };
        // A later request for the same side is the one waited for.
        let current = *slot == Some(id);
        if current {
            *slot = None;
        }
        // A jump asked for since (or back to the present since, for a
        // jump's page): this page no longer matters, failed or not.
        let superseded = match asked.page {
            Page::Latest => !current || w.around.is_some(),
            Page::Around(_) | Page::AroundSeq(_) => !current,
            Page::Older | Page::Newer => false,
        };
        if superseded {
            return;
        }
        let page = match result {
            Ok(Reply::Messaging(MessagingReply::History(page))) => page,
            Ok(_) => {
                w.error = Some((asked.page, BackendError::NotUnderstood.message().to_owned()));
                self.changed.entry(asked.channel).or_default();
                return;
            }
            Err(e) => {
                w.error = Some((asked.page, e.message().to_owned()));
                self.changed.entry(asked.channel).or_default();
                return;
            }
        };
        // A page for a window that moved on meanwhile (jumped, or dropped
        // that end) no longer fits it.
        let fits = match asked.page {
            Page::Latest | Page::Around(_) | Page::AroundSeq(_) => true,
            Page::Older => w.loaded && w.first_seq() == asked.at,
            Page::Newer => w.loaded && w.hi == asked.at,
        };
        if !fits {
            return;
        }
        // The window is a new page: what failed for the last one is past.
        let cleared = |p: &Page| *p == asked.page || (p.replaces() && asked.page.replaces());
        if w.error.as_ref().is_some_and(|(p, _)| cleared(p)) {
            w.error = None;
        }
        w.take(asked.page, page);
        let behind = w.behind();
        self.authors
            .extend(page.messages.iter().flat_map(ChatMessage::people));
        self.keep_context(page);
        self.changed.entry(asked.channel).or_default();
        if behind {
            self.want(asked.channel, Page::Newer);
        }
    }

    /// What a page (or a resync) brings besides its messages: the originals
    /// its replies quote and the threads under its messages.
    pub(super) fn keep_context(&mut self, page: &History) {
        self.authors
            .extend(page.quoted.iter().flat_map(ChatMessage::people));
        for original in &page.quoted {
            self.quoted.insert(original.id, original.clone());
        }
        for summary in &page.threads {
            self.threads.insert(summary.root, summary.clone());
        }
    }

    /// Where the app is in each channel it knows, for a resync: a loaded
    /// window's run (open: what changed is wanted too), else its head; at
    /// most [`limits::DELTAS_CURSORS_MAX`], the open channel first.
    #[must_use]
    pub fn resync_cursors(&self) -> Vec<ChannelCursor> {
        let mut out: Vec<ChannelCursor> = Vec::new();
        let opened = self.opened.iter().filter_map(|c| {
            let w = self.windows.get(c).filter(|w| w.loaded)?;
            Some(ChannelCursor {
                channel: *c,
                last_seq: w.hi,
                open: true,
            })
        });
        out.extend(opened);
        let mut heads: Vec<ChannelCursor> = self
            .heads
            .values()
            .filter(|h| !out.iter().any(|c| c.channel == h.channel_id))
            .map(|h| ChannelCursor {
                channel: h.channel_id,
                last_seq: h.last_seq,
                open: false,
            })
            .collect();
        heads.sort_by_key(|c| c.channel);
        out.extend(heads);
        out.truncate(limits::DELTAS_CURSORS_MAX);
        out
    }

    /// Cursors asking for the heads of those of `channels` whose head
    /// isn't known or asked for yet (C23: a conversation's unread needs
    /// its newest message): from nothing, heads only; in requests of at
    /// most [`limits::DELTAS_CURSORS_MAX`]. Send each and say so with
    /// [`Messages::asked_heads`].
    #[must_use]
    pub fn missing_heads(
        &self,
        channels: impl IntoIterator<Item = ChannelId>,
    ) -> Vec<Vec<ChannelCursor>> {
        let asking: BTreeSet<ChannelId> = self.heading.values().flatten().copied().collect();
        let missing: BTreeSet<ChannelId> = channels
            .into_iter()
            .filter(|c| !self.heads.contains_key(c) && !asking.contains(c))
            .collect();
        let cursors: Vec<ChannelCursor> = missing
            .into_iter()
            .map(|channel| ChannelCursor {
                channel,
                last_seq: 0,
                open: false,
            })
            .collect();
        cursors
            .chunks(limits::DELTAS_CURSORS_MAX)
            .map(<[ChannelCursor]>::to_vec)
            .collect()
    }

    /// Heads request `id`, with `cursors`, is on its way.
    pub fn asked_heads(&mut self, id: CommandId, cursors: &[ChannelCursor]) {
        self.heading
            .insert(id, cursors.iter().map(|c| c.channel).collect());
    }

    /// A heads request answered: each head said (a channel with no message
    /// yet has none, nor does one refused); failed, they may be asked
    /// again.
    pub(super) fn heads_answered(&mut self, result: &Result<Reply, BackendError>) {
        if let Ok(Reply::Messaging(MessagingReply::Deltas(deltas))) = result {
            for delta in &deltas.channels {
                self.head_advanced(&delta.head);
            }
        }
    }

    /// Resync `id` is on its way (an older one is superseded).
    pub fn asked_resync(&mut self, id: CommandId) {
        self.resyncing = Some(id);
    }

    /// Resync `id` was answered with `result`: what changed, or, failed,
    /// pages for every window instead.
    pub(super) fn resync_answered(&mut self, result: &Result<Reply, BackendError>) {
        // Every channel caught up: gaps may be asked for again.
        self.filled_to.clear();
        match result {
            Ok(Reply::Messaging(MessagingReply::Deltas(deltas))) => self.resynced(deltas),
            Ok(_) => {}
            Err(_) => {
                let mut all: Vec<ChannelId> = self.windows.keys().copied().collect();
                all.sort();
                for channel in all {
                    self.catch_up(channel);
                }
            }
        }
    }

    /// Pages instead of deltas for `channel`: its newest page if its
    /// window has none; what came after its run, a page at a time, if it
    /// is at the newest (scrolled back, the newer side loads as it is
    /// read). Not while a page of that side is on its way.
    pub(super) fn catch_up(&mut self, channel: ChannelId) {
        let Some(w) = self.windows.get_mut(&channel) else {
            return;
        };
        // A jump's page on its way replaces the window when it comes.
        if w.newer.is_some() || w.around.is_some() {
            return;
        }
        if !w.loaded {
            w.error = None;
            self.want(channel, Page::Latest);
        } else if w.at_latest {
            self.want(channel, Page::Newer);
        }
    }

    /// A resync answered: each channel's head; an open one's new messages
    /// (as if pushed), its changed ones (replaced in place), the originals
    /// they quote and their threads; one the server can't give as deltas
    /// (too far behind) catches up by pages.
    pub(super) fn resynced(&mut self, deltas: &ChannelDeltas) {
        for delta in &deltas.channels {
            let channel = delta.head.channel_id;
            self.head_advanced(&delta.head);
            if delta.reload {
                self.catch_up(channel);
                continue;
            }
            match self.windows.get_mut(&channel) {
                // At the newest: every message since it is here, so the
                // run reaches the head (changes left no gap behind).
                Some(w) if w.loaded && w.at_latest => {
                    let mut added = Vec::new();
                    for m in &delta.messages {
                        self.authors.extend(m.people());
                        if w.insert(m.clone()) {
                            added.push(MessageKey::Server(m.id));
                        }
                    }
                    w.hi = w.hi.max(delta.head.last_seq);
                    w.last_seq = w.last_seq.max(delta.head.last_seq);
                    w.absorb();
                    self.changed.entry(channel).or_default().extend(added);
                }
                _ => {
                    for m in &delta.messages {
                        self.live(m.clone());
                    }
                }
            }
            for now in &delta.updated {
                if self.amend(channel, now.id, |m| m.clone_from(now)) {
                    self.authors.extend(now.people());
                }
            }
            self.authors
                .extend(delta.quoted.iter().flat_map(ChatMessage::people));
            for original in &delta.quoted {
                self.quoted.insert(original.id, original.clone());
            }
            for summary in &delta.threads {
                self.threads.insert(summary.root, summary.clone());
            }
            if !delta.updated.is_empty() || !delta.threads.is_empty() {
                self.changed.entry(channel).or_default();
            }
        }
    }
}
