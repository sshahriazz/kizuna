//! Messages per channel for the message list (slices 6.1, 6.2); the
//! channels this connection subscribes to; and each channel's head, kept
//! for unread (8.3).
//!
//! - **A window per channel:** each opened channel keeps a loaded run of
//!   its messages ([`Window`]), in the channel's order (`seq`), each once
//!   (by id: the sender gets the reply and may get the push too, and the
//!   first to arrive stays). Opening a channel loads its newest page, once;
//!   the window is kept while the channel stays among the recently opened
//!   (subscribed), and forgotten when it drops off.
//! - **History:** older pages load above the window (when the caller asks
//!   for older), newer ones below it when it isn't at the newest (when it
//!   asks for newer), one request per side at a time. At most [`KEEP`]
//!   messages stay loaded per channel: loading past that drops the far
//!   end, which then has more to load again.
//! - **Live:** while the window reaches the newest message, messages
//!   pushed append to it. Scrolled away (not at the newest), they only move
//!   the channel's head on ([`Window::unseen`]); jumping to the present
//!   (when the caller asks) loads the newest page again.
//! - **Catching up:** a pushed message past the next one expected (a gap),
//!   and every signed-in connection (a reconnect), load what came after the
//!   window until it reaches the newest again (resync is 2.4).
//! - **Subscribing:** the open channel plus the [`RECENT`] most recently
//!   opened (at most [`messages::SUBSCRIBE_MAX`]), sent whenever that set
//!   changes and again on every signed-in connection (a reconnect, a
//!   sign-in). The server's answer is kept ([`Messages::subscribed`]); an
//!   answer to an older request is ignored.
//! - **Sending, optimistic (slice 6.3):** what you send is kept here at
//!   once ([`Messages::outgoing`], in the order written, by a local id),
//!   [`Delivery::Sending`] (or [`Delivery::Queued`] while not connected).
//!   The reply makes it the real message (by the signed-in person, with
//!   the server's id and seq) and it leaves the outbox; the message's push
//!   may come before or after the reply, and the message is kept once (by
//!   id). A refusal keeps it as [`Delivery::Failed`], with the reason:
//!   Retry ([`Messages::retry`]) sends it again under the same command id,
//!   so with the same idempotency key (a send that did commit, its answer
//!   lost, comes back as that same message), and a failed one can be
//!   discarded ([`Messages::discard`]). In memory only: the offline outbox
//!   that survives a restart is slice 6.7.
//! - Signing out or in forgets it all.
//!
//! The parts: [`Window`] and how pages change it (`window`), your messages
//! on their way (`outbox`), and here the store itself.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kizuna_client_core::backend::{
    BackendError, ChannelHead, ChannelId, ChatMessage, CommandId, HistoryAnchor, MessageId,
    MessagingReply, PersonId, Push, Reply, messages,
};

pub use self::outbox::{Delivery, LOCAL_PREFIX, LocalId, MessageKey, NOT_SENT, Outgoing};
pub use self::window::Window;

mod outbox;
mod window;

/// How many recently opened channels stay subscribed besides the open one
/// (the catalog's `messaging.subscribe_channels`: an LRU of 20).
pub const RECENT: usize = 20;

/// The most messages a channel keeps loaded: three pages.
pub const KEEP: usize = 3 * messages::HISTORY_PAGE_MAX as usize;

/// Which page of a channel's history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    /// The newest (opening the channel, jumping to the present).
    Latest,
    /// Above the window (scrolling up).
    Older,
    /// Below the window (scrolling down, catching up).
    Newer,
}

/// A page asked for: which channel, which page, and where the window was
/// when asked (a page that no longer fits the window is dropped).
#[derive(Debug, Clone)]
struct Asked {
    channel: ChannelId,
    page: Page,
    /// The window's first seq ([`Page::Older`]) or covered-to seq
    /// ([`Page::Newer`]) when asked.
    at: u64,
}

/// The messages store.
#[derive(Default)]
pub struct Messages {
    /// Each opened channel's window.
    windows: HashMap<ChannelId, Window>,
    heads: HashMap<ChannelId, ChannelHead>,
    /// Channels opened, most recent first (the first is open); at most
    /// [`RECENT`] + 1.
    opened: Vec<ChannelId>,
    /// What the server said this connection receives, and refused.
    subscribed: Vec<ChannelId>,
    refused: Vec<ChannelId>,
    /// The subscribe request on its way.
    subscribing: Option<CommandId>,
    /// Your messages on their way or failed, in the order written.
    outbox: Vec<Outgoing>,
    /// The last local id given.
    last_local: u64,
    /// Sends that reached the server since [`Messages::take_sent`]:
    /// (channel, local id, message id).
    sent: Vec<(ChannelId, LocalId, MessageId)>,
    /// Why sends failed since [`Messages::take_failed`].
    failed: Vec<BackendError>,
    /// Pages on their way.
    asked: HashMap<CommandId, Asked>,
    /// Pages to ask for (the caller sends them).
    wanted_pages: Vec<(ChannelId, Page)>,
    /// Channels whose window changed since [`Messages::take_changed`], with
    /// the messages that arrived live.
    changed: BTreeMap<ChannelId, Vec<MessageKey>>,
    /// Authors of messages added since [`Messages::take_authors`].
    authors: BTreeSet<PersonId>,
    /// Channels whose head moved since [`Messages::take_heads`].
    moved: BTreeSet<ChannelId>,
}

impl Messages {
    /// `channel`'s loaded messages, oldest first.
    #[must_use]
    pub fn get(&self, channel: ChannelId) -> &[ChatMessage] {
        self.windows.get(&channel).map_or(&[], |w| &w.messages)
    }

    /// `channel`'s window (while it is among the recently opened).
    #[must_use]
    pub fn window(&self, channel: ChannelId) -> Option<&Window> {
        self.windows.get(&channel)
    }

    /// Where `channel` is, as the server last said (since the app opened).
    #[must_use]
    pub fn head(&self, channel: ChannelId) -> Option<&ChannelHead> {
        self.heads.get(&channel)
    }

    /// The channels whose head is known (what [`Messages::clear`] forgets
    /// besides the windows), in no particular order.
    pub fn head_channels(&self) -> impl Iterator<Item = ChannelId> + '_ {
        self.heads.keys().copied()
    }

    /// The channel open now (the most recently opened).
    #[must_use]
    pub fn open(&self) -> Option<ChannelId> {
        self.opened.first().copied()
    }

    /// The channels to subscribe to: the open one, then the recently
    /// opened, most recent first.
    #[must_use]
    pub fn wanted(&self) -> Vec<ChannelId> {
        let mut out = self.opened.clone();
        out.truncate(messages::SUBSCRIBE_MAX);
        out
    }

    /// The channels this connection receives, as the server last said.
    #[must_use]
    pub fn subscribed(&self) -> &[ChannelId] {
        &self.subscribed
    }

    /// The channels the server wouldn't send (unknown, or not visible).
    #[must_use]
    pub fn refused(&self) -> &[ChannelId] {
        &self.refused
    }

    /// `channel` is open now; true if the channels to subscribe to changed
    /// (not just their order). Its newest page is wanted if it has none;
    /// the windows of channels no longer recent are forgotten.
    pub fn opened(&mut self, channel: ChannelId) -> bool {
        let before: BTreeSet<ChannelId> = self.opened.iter().copied().collect();
        self.opened.retain(|c| *c != channel);
        self.opened.insert(0, channel);
        self.opened.truncate(RECENT + 1);
        let after: BTreeSet<ChannelId> = self.opened.iter().copied().collect();
        self.windows.retain(|c, _| after.contains(c));
        self.windows.entry(channel).or_default();
        self.want_latest(channel);
        before != after
    }

    /// Wants `channel`'s newest page if it has none and none is coming.
    fn want_latest(&mut self, channel: ChannelId) {
        if let Some(w) = self.windows.get(&channel)
            && !w.loaded
            && w.newer.is_none()
            && w.error.is_none()
        {
            self.want(channel, Page::Latest);
        }
    }

    /// Wants that page; false if it was wanted already.
    fn want(&mut self, channel: ChannelId, page: Page) -> bool {
        let entry = (channel, page);
        if self.wanted_pages.contains(&entry) {
            return false;
        }
        self.wanted_pages.push(entry);
        true
    }

    /// Wants the page above `channel`'s window; false if there is none to
    /// load or one is on its way.
    pub fn want_older(&mut self, channel: ChannelId) -> bool {
        let Some(w) = self.windows.get(&channel) else {
            return false;
        };
        if !w.loaded || !w.more_before || w.older.is_some() {
            return false;
        }
        self.want(channel, Page::Older)
    }

    /// Wants the page below `channel`'s window (away from the newest).
    pub fn want_newer(&mut self, channel: ChannelId) -> bool {
        let Some(w) = self.windows.get(&channel) else {
            return false;
        };
        if !w.loaded || w.at_latest || w.newer.is_some() {
            return false;
        }
        self.want(channel, Page::Newer)
    }

    /// Back to the newest: wants the newest page again unless the window
    /// already reaches it (and loaded fine); false if nothing is asked.
    pub fn want_present(&mut self, channel: ChannelId) -> bool {
        let Some(w) = self.windows.get_mut(&channel) else {
            return false;
        };
        if (w.at_latest && w.loaded) || (!w.loaded && w.newer.is_some()) {
            return false;
        }
        if matches!(w.error, Some((Page::Latest, _))) {
            w.error = None;
        }
        self.want(channel, Page::Latest)
    }

    /// On every signed-in connection: the newest page for windows without
    /// one, and what came after for those at the newest (catching up).
    /// Pages still on their way are sent again by the backend.
    pub fn reconnected(&mut self) {
        let mut catch_up = Vec::new();
        for (channel, w) in &mut self.windows {
            if w.newer.is_some() {
                continue;
            }
            if !w.loaded {
                w.error = None;
                catch_up.push((*channel, Page::Latest));
            } else if w.at_latest {
                catch_up.push((*channel, Page::Newer));
            }
        }
        catch_up.sort();
        for (channel, page) in catch_up {
            self.want(channel, page);
        }
    }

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
            Page::Latest => 0,
            Page::Older => w.first_seq(),
            Page::Newer => w.hi,
        };
        match page {
            Page::Older => w.older = Some(id),
            Page::Latest | Page::Newer => w.newer = Some(id),
        }
        self.asked.insert(id, Asked { channel, page, at });
    }

    /// The subscribe request on its way (the latest asked), if any.
    #[must_use]
    pub fn subscribing(&self) -> Option<CommandId> {
        self.subscribing
    }

    /// Subscribe request `id` is on its way (an older one is superseded).
    pub fn asked_subscribe(&mut self, id: CommandId) {
        self.subscribing = Some(id);
    }

    /// The server's answer to command `id`; true if what is subscribed (or
    /// refused) changed. Pages and sends say what they changed at
    /// [`Messages::take_changed`] and the others.
    pub fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) -> bool {
        if self.subscribing == Some(id) {
            self.subscribing = None;
            if let Ok(Reply::Messaging(MessagingReply::Subscribed { channels, refused })) = result
                && (self.subscribed != *channels || self.refused != *refused)
            {
                self.subscribed.clone_from(channels);
                self.refused.clone_from(refused);
                return true;
            }
            return false;
        }
        if let Some(asked) = self.asked.remove(&id) {
            self.paged(id, &asked, result);
            return false;
        }
        self.send_answered(id, result);
        false
    }

    /// A page arrived (or failed).
    fn paged(&mut self, id: CommandId, asked: &Asked, result: &Result<Reply, BackendError>) {
        let Some(w) = self.windows.get_mut(&asked.channel) else {
            return;
        };
        let slot = match asked.page {
            Page::Older => &mut w.older,
            Page::Latest | Page::Newer => &mut w.newer,
        };
        // A later request for the same side is the one waited for.
        if *slot == Some(id) {
            *slot = None;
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
            Page::Latest => true,
            Page::Older => w.loaded && w.first_seq() == asked.at,
            Page::Newer => w.loaded && w.hi == asked.at,
        };
        if !fits {
            return;
        }
        if w.error.as_ref().is_some_and(|(p, _)| *p == asked.page) {
            w.error = None;
        }
        w.take(asked.page, page);
        let behind = w.behind();
        self.authors
            .extend(page.messages.iter().map(|m| m.author_id));
        self.changed.entry(asked.channel).or_default();
        if behind {
            self.want(asked.channel, Page::Newer);
        }
    }

    /// Something the server pushed.
    pub fn pushed(&mut self, push: &Push) {
        match push {
            Push::MessagePosted(m) => self.live(m.clone()),
            Push::ChannelHeadAdvanced(head) => {
                let newer = self
                    .heads
                    .get(&head.channel_id)
                    .is_none_or(|have| head.last_seq > have.last_seq);
                if newer {
                    self.heads.insert(head.channel_id, head.clone());
                    self.moved.insert(head.channel_id);
                }
                if let Some(w) = self.windows.get_mut(&head.channel_id) {
                    w.last_seq = w.last_seq.max(head.last_seq);
                }
            }
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::PreferencesUpdated(_)
            | Push::WorkspaceCreated(_)
            | Push::LayoutUpdated(_)
            | Push::ProfileUpdated(_)
            | Push::PresenceChanged(_)
            | Push::WorkspaceUpdated(_)
            | Push::WorkspacesReordered(_)
            | Push::MemberLeft(_)
            | Push::InviteReceived(_)
            | Push::WorkspaceJoined(_)
            | Push::ChannelCreated(_)
            | Push::CategoryCreated(_)
            | Push::ChannelUpdated(_)
            | Push::ChannelArchived(_)
            | Push::ChannelJoined(_)
            | Push::ChannelLeft(_)
            | Push::ChannelHidden(_)
            | Push::DmUpdated(_)
            | Push::DmLeft { .. }
            | Push::ThreadFollowing(_)
            | Push::ForumPostCreated(_)
            | Push::ForumPostUpdated(_)
            | Push::ForumTagsUpdated(_) => {}
        }
    }

    /// A message that just arrived (pushed, or the reply to a send): added
    /// while the window reaches the newest (or before its first page),
    /// otherwise counted as unseen. A gap behind it wants what's missing.
    fn live(&mut self, m: ChatMessage) {
        let channel = m.channel_id;
        let Some(w) = self.windows.get_mut(&channel) else {
            return;
        };
        w.last_seq = w.last_seq.max(m.seq);
        if w.loaded && !w.at_latest {
            if m.seq > w.hi {
                w.unseen += 1;
                self.changed.entry(channel).or_default();
            }
            return;
        }
        let (id, author) = (m.id, m.author_id);
        if !w.insert(m) {
            return;
        }
        w.absorb();
        let behind = w.behind();
        self.authors.insert(author);
        self.changed
            .entry(channel)
            .or_default()
            .push(MessageKey::Server(id));
        if behind {
            self.want(channel, Page::Newer);
        }
    }

    /// `channel`'s window changed (a page went out: it is loading).
    pub fn mark_changed(&mut self, channel: ChannelId) {
        self.changed.entry(channel).or_default();
    }

    /// The channels whose window changed since last asked, each with the
    /// messages that arrived live (empty: history moved).
    pub fn take_changed(&mut self) -> BTreeMap<ChannelId, Vec<MessageKey>> {
        std::mem::take(&mut self.changed)
    }

    /// The authors of the messages added since last asked.
    pub fn take_authors(&mut self) -> BTreeSet<PersonId> {
        std::mem::take(&mut self.authors)
    }

    /// The channels whose head moved since last asked.
    pub fn take_heads(&mut self) -> BTreeSet<ChannelId> {
        std::mem::take(&mut self.moved)
    }

    /// Forgets everything, your messages on their way too (signed out, or
    /// someone else signed in: their answers are ignored); the channels
    /// that had windows or messages of yours.
    pub fn clear(&mut self) -> Vec<ChannelId> {
        let mut had: BTreeSet<ChannelId> = self.windows.keys().copied().collect();
        had.extend(self.outbox.iter().map(|o| o.channel));
        // Local ids stay unique for the run.
        let last_local = self.last_local;
        *self = Self {
            last_local,
            ..Self::default()
        };
        had.into_iter().collect()
    }
}

#[cfg(test)]
mod tests;
