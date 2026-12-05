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
//! - **History:** older pages load above the window
//!   ([`crate::Session::load_older`]), newer ones below it when it isn't
//!   at the newest ([`crate::Session::load_newer`]), one request per side
//!   at a time. At most [`KEEP`] messages stay loaded per channel: loading
//!   past that drops the far end, which then has more to load again.
//! - **Live:** while the window reaches the newest message, messages
//!   pushed append to it. Scrolled away (not at the newest), they only move
//!   the channel's head on ([`Window::unseen`]); jumping to the present
//!   ([`crate::Session::jump_to_present`]) loads the newest page again.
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

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kizuna_client_core::backend::{
    BackendError, ChannelHead, ChatMessage, Command, CommandId, History, HistoryAnchor,
    MessageKind, Push, Reply, messages,
};

/// How many recently opened channels stay subscribed besides the open one
/// (the catalog's `messaging.subscribe_channels`: an LRU of 20).
pub const RECENT: usize = 20;

/// The most messages a channel keeps loaded: three pages.
pub const KEEP: usize = 3 * messages::HISTORY_PAGE_MAX as usize;

/// Where a message of yours is on its way to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// On its way: the server hasn't answered yet.
    Sending,
    /// Written while not connected: it goes out once the connection is
    /// back.
    Queued,
    /// The server couldn't take it (why, in its words): Retry, or discard.
    Failed(BackendError),
}

/// A message of yours not in the channel yet: on its way, or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// Its id here until the server gives it one ("local-3"); never a
    /// server id.
    pub local_id: String,
    pub channel: String,
    /// As it is sent (checked with [`messages::body`]).
    pub text: String,
    /// The signed-in person.
    pub author: String,
    /// When it was written (ms since the epoch).
    pub written_at_ms: i64,
    pub delivery: Delivery,
    /// The command carrying it: its id is the idempotency key, so Retry
    /// goes under it again.
    command: CommandId,
}

/// The prefix of local ids ([`Outgoing::local_id`]).
pub const LOCAL_PREFIX: &str = "local-";

/// "Your message couldn't be sent. Retry from its actions." (heard once
/// when sends fail; not for going too fast, which says "Slow down").
pub const NOT_SENT: &str = "Your message couldn't be sent. Retry from its actions.";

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
    channel: String,
    page: Page,
    /// The window's first seq ([`Page::Older`]) or covered-to seq
    /// ([`Page::Newer`]) when asked.
    at: u64,
}

/// A channel's loaded messages and where they sit in its history.
#[derive(Debug, Default, Clone)]
pub struct Window {
    /// By `seq`, each once.
    messages: Vec<ChatMessage>,
    /// The newest page has arrived once.
    loaded: bool,
    /// There are older messages than the first here.
    more_before: bool,
    /// The window reaches the newest message: pushed ones append.
    at_latest: bool,
    /// Every message from the first here up to this seq is here.
    hi: u64,
    /// The channel's newest seq, as last heard.
    last_seq: u64,
    older: Option<CommandId>,
    /// The newest page, or the page below, on its way.
    newer: Option<CommandId>,
    error: Option<(Page, String)>,
    /// Messages pushed while away from the newest.
    unseen: usize,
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

    fn first_seq(&self) -> u64 {
        self.messages.first().map_or(0, |m| m.seq)
    }

    /// Adds `m` in its place; false if it is here already.
    fn insert(&mut self, m: ChatMessage) -> bool {
        if self.messages.iter().any(|have| have.id == m.id) {
            return false;
        }
        let at = self
            .messages
            .partition_point(|have| (have.seq, &have.id) < (m.seq, &m.id));
        self.messages.insert(at, m);
        true
    }

    /// Moves `hi` on over the messages that follow it without a gap.
    fn absorb(&mut self) {
        let from = self.messages.partition_point(|m| m.seq <= self.hi);
        for m in &self.messages[from..] {
            if m.seq == self.hi + 1 {
                self.hi = m.seq;
            } else {
                break;
            }
        }
    }

    /// Wants the page after `hi`: at the newest, but behind the channel.
    fn behind(&self) -> bool {
        self.loaded && self.at_latest && self.newer.is_none() && self.last_seq > self.hi
    }
}

/// The messages store.
#[derive(Default)]
pub struct Messages {
    /// Each opened channel's window.
    windows: HashMap<String, Window>,
    heads: HashMap<String, ChannelHead>,
    /// Channels opened, most recent first (the first is open); at most
    /// [`RECENT`] + 1.
    opened: Vec<String>,
    /// What the server said this connection receives, and refused.
    subscribed: Vec<String>,
    refused: Vec<String>,
    /// The subscribe request on its way.
    subscribing: Option<CommandId>,
    /// Your messages on their way or failed, in the order written.
    outbox: Vec<Outgoing>,
    /// The last local id given.
    last_local: u64,
    /// Sends that reached the server since [`Messages::take_sent`]:
    /// (channel, local id, message id).
    sent: Vec<(String, String, String)>,
    /// Why sends failed since [`Messages::take_failed`].
    failed: Vec<BackendError>,
    /// Pages on their way.
    asked: HashMap<CommandId, Asked>,
    /// Pages to ask for (the session sends them).
    wanted_pages: Vec<(String, Page)>,
    /// Channels whose window changed since [`Messages::take_changed`], with
    /// the ids of the messages that arrived live.
    changed: BTreeMap<String, Vec<String>>,
    /// Authors of messages added since [`Messages::take_authors`].
    authors: BTreeSet<String>,
    /// Channels whose head moved since [`Messages::take_heads`].
    moved: BTreeSet<String>,
}

impl Messages {
    /// `channel`'s loaded messages, oldest first.
    #[must_use]
    pub fn get(&self, channel: &str) -> &[ChatMessage] {
        self.windows.get(channel).map_or(&[], |w| &w.messages)
    }

    /// `channel`'s window (while it is among the recently opened).
    #[must_use]
    pub fn window(&self, channel: &str) -> Option<&Window> {
        self.windows.get(channel)
    }

    /// Where `channel` is, as the server last said (since the app opened).
    #[must_use]
    pub fn head(&self, channel: &str) -> Option<&ChannelHead> {
        self.heads.get(channel)
    }

    /// The channel open now (the most recently opened).
    #[must_use]
    pub fn open(&self) -> Option<&str> {
        self.opened.first().map(String::as_str)
    }

    /// The channels to subscribe to: the open one, then the recently
    /// opened, most recent first.
    #[must_use]
    pub fn wanted(&self) -> Vec<String> {
        let mut out = self.opened.clone();
        out.truncate(messages::SUBSCRIBE_MAX);
        out
    }

    /// The channels this connection receives, as the server last said.
    #[must_use]
    pub fn subscribed(&self) -> &[String] {
        &self.subscribed
    }

    /// The channels the server wouldn't send (unknown, or not visible).
    #[must_use]
    pub fn refused(&self) -> &[String] {
        &self.refused
    }

    /// A message of yours on its way to `channel` (sending or queued).
    #[must_use]
    pub fn sending_to(&self, channel: &str) -> bool {
        self.outbox
            .iter()
            .any(|o| o.channel == channel && !matches!(o.delivery, Delivery::Failed(_)))
    }

    /// Your messages in `channel` the server doesn't have yet (on their
    /// way, or failed), in the order written.
    pub fn outgoing(&self, channel: &str) -> impl Iterator<Item = &Outgoing> {
        self.outbox.iter().filter(move |o| o.channel == channel)
    }

    /// Your message `local_id` while the server doesn't have it.
    #[must_use]
    pub fn outgoing_message(&self, local_id: &str) -> Option<&Outgoing> {
        self.outbox.iter().find(|o| o.local_id == local_id)
    }

    /// `channel` is open now; true if the channels to subscribe to changed
    /// (not just their order). Its newest page is wanted if it has none;
    /// the windows of channels no longer recent are forgotten.
    pub(crate) fn opened(&mut self, channel: &str) -> bool {
        let before: BTreeSet<String> = self.opened.iter().cloned().collect();
        self.opened.retain(|c| c != channel);
        self.opened.insert(0, channel.to_owned());
        self.opened.truncate(RECENT + 1);
        let after: BTreeSet<String> = self.opened.iter().cloned().collect();
        self.windows.retain(|c, _| after.contains(c));
        self.windows.entry(channel.to_owned()).or_default();
        self.want_latest(channel);
        before != after
    }

    /// Wants `channel`'s newest page if it has none and none is coming.
    fn want_latest(&mut self, channel: &str) {
        if let Some(w) = self.windows.get(channel)
            && !w.loaded
            && w.newer.is_none()
            && w.error.is_none()
        {
            self.want(channel, Page::Latest);
        }
    }

    /// Wants that page; false if it was wanted already.
    fn want(&mut self, channel: &str, page: Page) -> bool {
        let entry = (channel.to_owned(), page);
        if self.wanted_pages.contains(&entry) {
            return false;
        }
        self.wanted_pages.push(entry);
        true
    }

    /// Wants the page above `channel`'s window; false if there is none to
    /// load or one is on its way.
    pub(crate) fn want_older(&mut self, channel: &str) -> bool {
        let Some(w) = self.windows.get(channel) else {
            return false;
        };
        if !w.loaded || !w.more_before || w.older.is_some() {
            return false;
        }
        self.want(channel, Page::Older)
    }

    /// Wants the page below `channel`'s window (away from the newest).
    pub(crate) fn want_newer(&mut self, channel: &str) -> bool {
        let Some(w) = self.windows.get(channel) else {
            return false;
        };
        if !w.loaded || w.at_latest || w.newer.is_some() {
            return false;
        }
        self.want(channel, Page::Newer)
    }

    /// Back to the newest: wants the newest page again unless the window
    /// already reaches it (and loaded fine); false if nothing is asked.
    pub(crate) fn want_present(&mut self, channel: &str) -> bool {
        let Some(w) = self.windows.get_mut(channel) else {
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
    pub(crate) fn reconnected(&mut self) {
        let mut catch_up = Vec::new();
        for (channel, w) in &mut self.windows {
            if w.newer.is_some() {
                continue;
            }
            if !w.loaded {
                w.error = None;
                catch_up.push((channel.clone(), Page::Latest));
            } else if w.at_latest {
                catch_up.push((channel.clone(), Page::Newer));
            }
        }
        catch_up.sort();
        for (channel, page) in catch_up {
            self.want(&channel, page);
        }
    }

    /// The pages wanted since last asked, each as the command to send.
    pub(crate) fn take_pages(&mut self) -> Vec<(String, Page, HistoryAnchor)> {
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
    pub(crate) fn asked_page(&mut self, id: CommandId, channel: &str, page: Page) {
        let Some(w) = self.windows.get_mut(channel) else {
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
        self.asked.insert(
            id,
            Asked {
                channel: channel.to_owned(),
                page,
                at,
            },
        );
    }

    /// Subscribe request `id` is on its way (an older one is superseded).
    pub(crate) fn asked_subscribe(&mut self, id: CommandId) {
        self.subscribing = Some(id);
    }

    /// You sent `text` (checked) to `channel` as command `command`; its
    /// local id. It shows at once, as arrived live.
    pub(crate) fn asked_send(
        &mut self,
        command: CommandId,
        channel: &str,
        text: String,
        author: String,
        written_at_ms: i64,
    ) -> String {
        self.last_local += 1;
        let local_id = format!("{LOCAL_PREFIX}{}", self.last_local);
        self.outbox.push(Outgoing {
            local_id: local_id.clone(),
            channel: channel.to_owned(),
            text,
            author,
            written_at_ms,
            delivery: Delivery::Sending,
            command,
        });
        self.changed
            .entry(channel.to_owned())
            .or_default()
            .push(local_id.clone());
        local_id
    }

    /// Command `command` waits for the connection: a send of yours shows
    /// queued.
    pub(crate) fn queued(&mut self, command: CommandId) {
        if let Some(o) = self
            .outbox
            .iter_mut()
            .find(|o| o.command == command && o.delivery == Delivery::Sending)
        {
            o.delivery = Delivery::Queued;
            self.changed.entry(o.channel.clone()).or_default();
        }
    }

    /// Connected: what waited goes out now.
    pub(crate) fn connected(&mut self) {
        for o in &mut self.outbox {
            if o.delivery == Delivery::Queued {
                o.delivery = Delivery::Sending;
                self.changed.entry(o.channel.clone()).or_default();
            }
        }
    }

    /// Retry: failed message `local_id` goes again, under its command (the
    /// same idempotency key); the command to send again, or `None` if it
    /// isn't a failed one.
    pub(crate) fn retry(&mut self, local_id: &str) -> Option<(CommandId, Command)> {
        let o = self
            .outbox
            .iter_mut()
            .find(|o| o.local_id == local_id && matches!(o.delivery, Delivery::Failed(_)))?;
        o.delivery = Delivery::Sending;
        self.changed.entry(o.channel.clone()).or_default();
        Some((
            o.command,
            Command::SendMessage {
                channel: o.channel.clone(),
                text: o.text.clone(),
            },
        ))
    }

    /// Discards failed message `local_id` (never sent); false if it isn't
    /// a failed one.
    pub(crate) fn discard(&mut self, local_id: &str) -> bool {
        let Some(at) = self
            .outbox
            .iter()
            .position(|o| o.local_id == local_id && matches!(o.delivery, Delivery::Failed(_)))
        else {
            return false;
        };
        let o = self.outbox.remove(at);
        self.changed.entry(o.channel).or_default();
        true
    }

    /// Sends that reached the server since last asked: (channel, local
    /// id, the message's id).
    pub(crate) fn take_sent(&mut self) -> Vec<(String, String, String)> {
        std::mem::take(&mut self.sent)
    }

    /// Why sends failed since last asked.
    pub(crate) fn take_failed(&mut self) -> Vec<BackendError> {
        std::mem::take(&mut self.failed)
    }

    /// The server's answer to command `id`.
    pub(crate) fn replied(&mut self, id: CommandId, result: &Result<Reply, BackendError>) {
        if self.subscribing == Some(id) {
            self.subscribing = None;
            if let Ok(Reply::Subscribed { channels, refused }) = result {
                self.subscribed.clone_from(channels);
                self.refused.clone_from(refused);
            }
            return;
        }
        if let Some(asked) = self.asked.remove(&id) {
            self.paged(id, &asked, result);
            return;
        }
        let Some(at) = self
            .outbox
            .iter()
            .position(|o| o.command == id && !matches!(o.delivery, Delivery::Failed(_)))
        else {
            return;
        };
        let why = match result {
            Ok(Reply::MessageSent {
                id,
                seq,
                created_at_ms,
            }) => {
                let out = self.outbox.remove(at);
                self.sent
                    .push((out.channel.clone(), out.local_id, id.clone()));
                // Shown in its place now (its push, if it came first,
                // already is: kept once).
                self.changed.entry(out.channel.clone()).or_default();
                self.live(ChatMessage {
                    channel_id: out.channel,
                    id: id.clone(),
                    seq: *seq,
                    author_id: out.author,
                    kind: MessageKind::Text(out.text),
                    created_at_ms: *created_at_ms,
                });
                return;
            }
            Ok(_) => BackendError::Server("The server's answer wasn't understood.".to_owned()),
            Err(e) => e.clone(),
        };
        let o = &mut self.outbox[at];
        o.delivery = Delivery::Failed(why.clone());
        self.changed.entry(o.channel.clone()).or_default();
        self.failed.push(why);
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
            Ok(Reply::History(page)) => page,
            Ok(_) => {
                w.error = Some((
                    asked.page,
                    "The server's answer wasn't understood.".to_owned(),
                ));
                self.changed.entry(asked.channel.clone()).or_default();
                return;
            }
            Err(e) => {
                w.error = Some((asked.page, e.message().to_owned()));
                self.changed.entry(asked.channel.clone()).or_default();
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
        match asked.page {
            Page::Latest => latest(w, page),
            Page::Older => older(w, page),
            Page::Newer => newer(w, page),
        }
        let behind = w.behind();
        self.authors
            .extend(page.messages.iter().map(|m| m.author_id.clone()));
        self.changed.entry(asked.channel.clone()).or_default();
        if behind {
            self.want(&asked.channel, Page::Newer);
        }
    }

    /// Something the server pushed.
    pub(crate) fn pushed(&mut self, push: &Push) {
        match push {
            Push::MessagePosted(m) => self.live(m.clone()),
            Push::ChannelHeadAdvanced(head) => {
                let newer = self
                    .heads
                    .get(&head.channel_id)
                    .is_none_or(|have| head.last_seq > have.last_seq);
                if newer {
                    self.heads.insert(head.channel_id.clone(), head.clone());
                    self.moved.insert(head.channel_id.clone());
                }
                if let Some(w) = self.windows.get_mut(&head.channel_id) {
                    w.last_seq = w.last_seq.max(head.last_seq);
                }
            }
            Push::SessionOpened(_)
            | Push::SessionRevoked { .. }
            | Push::WorkspaceCreated(_)
            | Push::WorkspaceJoined(_)
            | Push::ChannelCreated(_)
            | Push::CategoryCreated(_) => {}
        }
    }

    /// A message that just arrived (pushed, or the reply to a send): added
    /// while the window reaches the newest (or before its first page),
    /// otherwise counted as unseen. A gap behind it wants what's missing.
    fn live(&mut self, m: ChatMessage) {
        let channel = m.channel_id.clone();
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
        let (id, author) = (m.id.clone(), m.author_id.clone());
        if !w.insert(m) {
            return;
        }
        w.absorb();
        let behind = w.behind();
        self.authors.insert(author);
        self.changed.entry(channel.clone()).or_default().push(id);
        if behind {
            self.want(&channel, Page::Newer);
        }
    }

    /// `channel`'s window changed (a page went out: it is loading).
    pub(crate) fn mark_changed(&mut self, channel: &str) {
        self.changed.entry(channel.to_owned()).or_default();
    }

    /// The channels whose window changed since last asked, each with the
    /// ids of the messages that arrived live (empty: history moved).
    pub(crate) fn take_changed(&mut self) -> BTreeMap<String, Vec<String>> {
        std::mem::take(&mut self.changed)
    }

    /// The authors of the messages added since last asked.
    pub(crate) fn take_authors(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.authors)
    }

    /// The channels whose head moved since last asked.
    pub(crate) fn take_heads(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.moved)
    }

    /// Forgets everything, your messages on their way too (signed out, or
    /// someone else signed in: their answers are ignored); the channels
    /// that had windows or messages of yours.
    pub(crate) fn clear(&mut self) -> Vec<String> {
        let mut had: BTreeSet<String> = self.windows.keys().cloned().collect();
        had.extend(self.outbox.iter().map(|o| o.channel.clone()));
        // Local ids stay unique for the run.
        let last_local = self.last_local;
        *self = Self {
            last_local,
            ..Self::default()
        };
        had.into_iter().collect()
    }
}

/// The newest page: the window is that page, and whatever arrived live
/// since it was read.
fn latest(w: &mut Window, page: &History) {
    let live: Vec<ChatMessage> = if w.loaded && !w.at_latest {
        Vec::new()
    } else {
        std::mem::take(&mut w.messages)
            .into_iter()
            .filter(|m| m.seq > page.last_seq)
            .collect()
    };
    w.messages.clear();
    for m in page.messages.iter().cloned().chain(live) {
        w.insert(m);
    }
    w.loaded = true;
    w.more_before = page.more_before;
    w.at_latest = !page.more_after;
    w.hi = page
        .messages
        .last()
        .map_or(page.last_seq, |m| m.seq)
        .max(if page.more_after { 0 } else { page.last_seq });
    w.last_seq = w.last_seq.max(page.last_seq);
    w.unseen = 0;
    w.absorb();
}

/// The page above: prepended; past [`KEEP`], the newest end is dropped.
fn older(w: &mut Window, page: &History) {
    for m in &page.messages {
        w.insert(m.clone());
    }
    w.more_before = page.more_before && !page.messages.is_empty();
    if w.messages.len() > KEEP {
        w.messages.truncate(KEEP);
        w.hi = w.messages.last().map_or(0, |m| m.seq);
        w.at_latest = false;
    }
}

/// The page below: appended; reaching the newest, live messages append
/// again; past [`KEEP`], the oldest end is dropped.
fn newer(w: &mut Window, page: &History) {
    for m in &page.messages {
        w.insert(m.clone());
    }
    let page_hi = page.messages.last().map_or(w.hi, |m| m.seq);
    // Catching up (live messages kept) and nothing after: done.
    let nothing_after = w.at_latest && page.messages.is_empty() && !page.more_after;
    w.last_seq = if nothing_after {
        // The channel is where the page and what arrived say, whatever was
        // heard before; what's still missing won't come this way (resync
        // is 2.4), so catching up ends.
        page.last_seq.max(w.messages.last().map_or(0, |m| m.seq))
    } else {
        w.last_seq.max(page.last_seq)
    };
    if nothing_after {
        w.hi = w.hi.max(w.last_seq);
    }
    if page.more_after {
        w.hi = w.hi.max(page_hi);
    } else {
        w.hi = w.hi.max(page_hi).max(page.last_seq);
        if !w.at_latest {
            // Back at the newest: what came meanwhile was only counted,
            // and is fetched next if the page was read before it.
            w.at_latest = true;
            w.unseen = 0;
            w.messages.retain(|m| m.seq <= w.hi);
        }
        w.absorb();
    }
    if w.messages.len() > KEEP {
        let drop = w.messages.len() - KEEP;
        w.messages.drain(..drop);
        w.more_before = true;
    }
}

#[cfg(test)]
mod tests;
