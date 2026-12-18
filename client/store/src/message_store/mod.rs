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
//! - **Catching up:** a signed-in connection that wasn't resumed resyncs
//!   (2.4: what changed in each channel, in one request), and pages load
//!   what came after a window the server can't give as deltas, until it
//!   reaches the newest again. A pushed message past the next one
//!   expected (a gap) waits: events can arrive out of order, so only a gap
//!   still open a while after it showed (an event past it, or the
//!   heartbeat's heads) is asked for, just those channels (`gaps`, O1).
//! - **Subscribing:** the open channel plus the [`RECENT`] most recently
//!   opened (at most [`messages::SUBSCRIBE_MAX`]), sent whenever that set
//!   changes and again at every catch-up (a connection the server didn't
//!   resume, a resync, a sign-in; a resumed session's subscriptions
//!   stand). The server's answer is kept ([`Messages::subscribed`]); an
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
//!   that survives a restart is slice 6.7. A send may carry a reply, a
//!   thread copy or a new forum post
//!   ([`SendOptions`](kizuna_client_core::backend::SendOptions)); one held for
//!   review waits as [`Delivery::Held`] until a moderator decides.
//! - **Changes (C22):** edits, deletes, reactions, pins, link cards and
//!   threads, pushed or answered, change the loaded message in place
//!   (`live`); your own are answered with their seq, which closes the gap
//!   they left in the channel's seqs (`changes`). Pages and pushes bring
//!   the originals replies quote ([`Messages::quoted`]) and the threads
//!   under messages ([`Messages::thread`]).
//! - **Slow mode (10.4):** a send's answer, or its refusal, says when the
//!   channel takes your next message ([`Messages::slow_mode_remaining`]).
//! - Signing out or in forgets it all.
//!
//! The parts: [`Window`] and how pages change it (`window`), pages asked
//! and answered (`paging`), what the server pushes (`live`), your changes
//! and slow mode (`changes`), your messages on their way (`outbox`), the
//! windows kept between runs (`cache`, O5), and here the store itself.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use kizuna_client_core::backend::{
    BackendError, ChannelHead, ChannelId, ChatMessage, CommandId, MessageId, MessagingReply,
    Moment, PersonId, Reply, ThreadSummary, messages,
};

use self::changes::Change;
pub use self::changes::MessageChange;
pub use self::outbox::{Delivery, LOCAL_PREFIX, LocalId, MessageKey, NOT_SENT, Outgoing};
pub use self::window::Window;

mod cache;
mod changes;
mod gaps;
mod live;
mod outbox;
mod paging;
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
    /// The page around a message (jumping to it: a search result, S15):
    /// the window becomes that page, as with [`Page::Latest`].
    Around(MessageId),
}

impl Page {
    /// The window becomes this page (not one added at an end).
    #[must_use]
    pub const fn replaces(self) -> bool {
        matches!(self, Self::Latest | Self::Around(_))
    }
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
    /// The resync on its way (2.4).
    resyncing: Option<CommandId>,
    /// Gaps being filled (O1): each request with its channels and the
    /// head each was asked for.
    filling: HashMap<CommandId, Vec<(ChannelId, u64)>>,
    /// The head each channel's last fill was for (`u64::MAX`: refused):
    /// not asked again until a head passes it; a full resync, the window
    /// forgotten, or the channel opened again forgets.
    filled_to: HashMap<ChannelId, u64>,
    /// Heads asked for (C23: where each conversation is, for unread),
    /// with the channels each asks about.
    heading: HashMap<CommandId, Vec<ChannelId>>,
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
    /// The originals replies quote, by id (7.2): kept while a window
    /// shows a reply to one it hasn't loaded.
    quoted: HashMap<MessageId, ChatMessage>,
    /// The threads under messages, by their root (9.3).
    threads: HashMap<MessageId, ThreadSummary>,
    /// Slow mode (10.4): when each channel takes your next message.
    slow_until: HashMap<ChannelId, Moment>,
    /// Your changes to messages on their way, by command (C22).
    changes: HashMap<CommandId, Change>,
    /// The signed-in person: their reactions pushed are theirs ("me").
    me: Option<PersonId>,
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

    /// The original that a loaded reply quotes, when it isn't loaded
    /// itself (7.2; the window's own message otherwise).
    #[must_use]
    pub fn quoted(&self, original: MessageId) -> Option<&ChatMessage> {
        self.quoted.get(&original)
    }

    /// The catalog's `thread_summary`: the thread under message `root`,
    /// as its list row shows it ("12 replies · last 3m ago" and who
    /// replied), when known (a page, a resync or a push brought it).
    #[must_use]
    pub fn thread(&self, root: MessageId) -> Option<&ThreadSummary> {
        self.threads.get(&root)
    }

    /// The catalog's `channel_pin_count`: the messages pinned in `channel`
    /// (its head's; the header shows it when above 0).
    #[must_use]
    pub fn pin_count(&self, channel: ChannelId) -> u32 {
        self.heads.get(&channel).map_or(0, |h| h.pin_count)
    }

    /// The catalog's `slow_mode_remaining`: how long until `channel` takes
    /// your next message (`None`: it does now; the server says, with a
    /// send's answer or its refusal, and doesn't slow its moderators).
    #[must_use]
    pub fn slow_mode_remaining(&self, channel: ChannelId, now: Moment) -> Option<Duration> {
        self.slow_until
            .get(&channel)
            .map(|until| *until - now)
            .filter(|left| !left.is_zero())
    }

    /// The signed-in person, whose reactions pushed are marked theirs
    /// (the engine keeps it current).
    pub fn set_me(&mut self, me: Option<PersonId>) {
        self.me = me;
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
        self.place(channel, 0)
    }

    /// `channel` is open beside the open one (a thread in the right panel,
    /// 9.3): kept and subscribed as the most recent after the open channel,
    /// which stays open. Its newest page is wanted if it has none, as on
    /// opening; true if the channels to subscribe to changed. With nothing
    /// open yet it is the first.
    pub fn opened_beside(&mut self, channel: ChannelId) -> bool {
        let at = usize::from(self.opened.first().is_some_and(|open| *open != channel));
        self.place(channel, at)
    }

    /// Puts `channel` at `at` among the opened (see [`Messages::opened`]).
    fn place(&mut self, channel: ChannelId, at: usize) -> bool {
        let before: BTreeSet<ChannelId> = self.opened.iter().copied().collect();
        self.opened.retain(|c| *c != channel);
        self.opened.insert(at.min(self.opened.len()), channel);
        self.opened.truncate(RECENT + 1);
        let after: BTreeSet<ChannelId> = self.opened.iter().copied().collect();
        self.windows.retain(|c, _| after.contains(c));
        // What a fill brought goes with the window, and opening it again
        // counts its gaps again.
        self.filled_to
            .retain(|c, _| *c != channel && after.contains(c));
        self.windows.entry(channel).or_default();
        self.want_latest(channel);
        before != after
    }

    /// Wants `channel`'s newest page if it has none and none is coming.
    fn want_latest(&mut self, channel: ChannelId) {
        if let Some(w) = self.windows.get(&channel)
            && !w.loaded
            && w.newer.is_none()
            && w.around.is_none()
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
        // Back to the present instead of a message on its way (its page
        // no longer fits when it comes).
        let jumping = w.around.take().is_some();
        self.wanted_pages
            .retain(|(c, p)| *c != channel || !matches!(p, Page::Around(_)));
        if (w.at_latest && w.loaded) || (!w.loaded && w.newer.is_some()) {
            return jumping;
        }
        if w.error.as_ref().is_some_and(|(p, _)| p.replaces()) {
            w.error = None;
        }
        self.want(channel, Page::Latest)
    }

    /// Jumping to `message` of `channel` (opened): wants the page around
    /// it unless the window has it loaded already (the list shows it
    /// there); false if nothing is asked. The newest page still to be
    /// asked for (just opened) gives way to it, and one on its way no
    /// longer fits when it arrives.
    pub fn want_around(&mut self, channel: ChannelId, message: MessageId) -> bool {
        let Some(w) = self.windows.get_mut(&channel) else {
            return false;
        };
        let page = Page::Around(message);
        if w.loaded && w.messages.iter().any(|m| m.id == message) {
            // Shown where it is: a jump elsewhere still to come is off.
            w.around = None;
            self.wanted_pages
                .retain(|(c, p)| *c != channel || !matches!(p, Page::Around(_)));
            return false;
        }
        let on_its_way = w
            .around
            .and_then(|id| self.asked.get(&id))
            .is_some_and(|a| a.page == page);
        if on_its_way || self.wanted_pages.contains(&(channel, page)) {
            return false;
        }
        if w.error.as_ref().is_some_and(|(p, _)| p.replaces()) {
            w.error = None;
        }
        self.wanted_pages
            .retain(|(c, p)| *c != channel || !p.replaces());
        self.want(channel, page)
    }

    /// The jump to a message of `channel` is called off (the reader moved
    /// the list, or left the channel): its page, still to be asked for or
    /// on its way, no longer replaces the window when it comes. A window
    /// with no page yet wants the newest again. False if no jump was on.
    pub fn stop_around(&mut self, channel: ChannelId) -> bool {
        let Some(w) = self.windows.get_mut(&channel) else {
            return false;
        };
        let on = w.around.take().is_some();
        let before = self.wanted_pages.len();
        self.wanted_pages
            .retain(|(c, p)| *c != channel || !matches!(p, Page::Around(_)));
        let wanted = self.wanted_pages.len() != before;
        if on || wanted {
            self.want_latest(channel);
        }
        on || wanted
    }

    /// At every catch-up, and on a resumed connection: the newest page for
    /// windows without one. At a catch-up the rest catch up by a resync
    /// ([`Messages::resync_cursors`]: edits, deletes and threads come back
    /// too), or by pages where the server can't give the gap as deltas;
    /// resumed, by the replay. Pages still on their way are sent again by
    /// the backend.
    pub fn reconnected(&mut self) {
        let mut unloaded: Vec<ChannelId> = self
            .windows
            .iter()
            .filter(|(_, w)| !w.loaded)
            .map(|(c, _)| *c)
            .collect();
        unloaded.sort();
        for channel in unloaded {
            self.catch_up(channel);
        }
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
        if self.resyncing == Some(id) {
            self.resyncing = None;
            self.resync_answered(result);
            return false;
        }
        if let Some(asked) = self.filling.remove(&id) {
            self.filled(&asked, result);
            return false;
        }
        if self.heading.remove(&id).is_some() {
            self.heads_answered(result);
            return false;
        }
        if let Some(change) = self.changes.remove(&id) {
            self.change_answered(&change, result);
            return false;
        }
        self.send_answered(id, result);
        false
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
        // Local ids stay unique for the run; who is signed in is the
        // engine's to say.
        let (last_local, me) = (self.last_local, self.me);
        *self = Self {
            last_local,
            me,
            ..Self::default()
        };
        had.into_iter().collect()
    }
}

#[cfg(test)]
mod tests;
