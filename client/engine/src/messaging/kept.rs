//! What the backend's events do to messaging's stores (C22): the pins
//! panels, saved and scheduled messages, drafts, held messages and who is
//! typing. The messages store's own (changes, threads, slow mode) is
//! `events`'s, at settle.

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, MessagingReply, Moment, Push, Reply, WorkspaceId,
};
use kizuna_client_store::HeldMessages;

use crate::{Engine, Topic};

impl Engine {
    /// Command `id`'s answer, for messaging's stores.
    pub(crate) fn messaging_answered(
        &mut self,
        id: CommandId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) {
        if let Some(channel) = self.pins.replied(id, result) {
            self.topics.mark(Topic::Pins(channel));
        }
        let mut saved = self.saved.replied(id, result);
        // A resync's whole lists (G37): every message held of each open
        // channel is known.
        if let Ok(Reply::Messaging(MessagingReply::Deltas(deltas))) = result {
            for c in &deltas.saved {
                saved |= self
                    .saved
                    .whole(c.channel, self.messages.get(c.channel), &c.items);
            }
        }
        if saved {
            self.topics.mark(Topic::Saved);
        }
        if self.scheduled.replied(id, result) {
            self.topics.mark(Topic::Scheduled);
        }
        if self.drafts.replied(id, result) {
            self.topics.mark(Topic::Drafts);
        }
        if let Some(workspace) = self.held_messages.replied(id, result) {
            self.topics.mark(Topic::Held(workspace));
        }
        self.refetch_kept(now);
    }

    /// Something the server pushed, at `now`, for messaging's stores.
    pub(crate) fn messaging_pushed(&mut self, push: &Push, now: Moment) {
        if let Some(channel) = self.pins.pushed(push) {
            self.topics.mark(Topic::Pins(channel));
        }
        if self.saved.pushed(push) {
            self.topics.mark(Topic::Saved);
        }
        if self.scheduled.pushed(push) {
            self.topics.mark(Topic::Scheduled);
        }
        if self.drafts.pushed(push) {
            self.topics.mark(Topic::Drafts);
        }
        if let Some(workspace) = self.held_messages.pushed(push) {
            self.topics.mark(Topic::Held(workspace));
        }
        if let Some(channel) = self.typing.pushed(push, now) {
            self.topics.mark(Topic::Typing(channel));
        }
        self.refetch_kept(now);
    }

    /// A signed-in connection opened: what was asked for starts from the
    /// server's first pages again. Saved marks are unknown until the
    /// catch-up's deltas, pages or list cover them (saves made meanwhile
    /// elsewhere weren't pushed here; G37).
    pub(crate) fn messaging_welcomed(&mut self, now: Moment) {
        if self.saved.caught_up() {
            self.topics.mark(Topic::Saved);
        }
        let pins: Vec<ChannelId> = self.pins.channels().collect();
        for channel in pins {
            self.fetch_pins(channel, now);
        }
        if self.saved.wanted() {
            self.fetch_saved(self.saved.first_page(), now);
        }
        if self.scheduled.wanted() {
            self.fetch_scheduled(now);
        }
        if self.drafts.wanted() {
            self.fetch_drafts(now);
        }
        let held: Vec<WorkspaceId> = self.held_messages.workspaces().collect();
        for workspace in held {
            self.fetch_held(HeldMessages::first_page(workspace), now);
        }
    }

    /// Forgets the pins, saved and scheduled messages, drafts, recent
    /// searches, held messages and who is typing (someone else, or nobody, is signed
    /// in).
    pub(crate) fn forget_messaging(&mut self) {
        for channel in self.pins.clear() {
            self.topics.mark(Topic::Pins(channel));
        }
        if *self.saved() != Default::default() {
            self.saved.clear();
            self.topics.mark(Topic::Saved);
        }
        if *self.scheduled() != Default::default() {
            self.scheduled.clear();
            self.topics.mark(Topic::Scheduled);
        }
        if *self.drafts() != Default::default() {
            self.drafts.clear();
            self.topics.mark(Topic::Drafts);
        }
        if self.recent_searches.clear() {
            self.topics.mark(Topic::RecentSearches);
        }
        for workspace in self.held_messages.clear() {
            self.topics.mark(Topic::Held(workspace));
        }
        for channel in self.typing.clear() {
            self.topics.mark(Topic::Typing(channel));
        }
    }

    /// The typing signals expired by `now` end.
    pub(crate) fn typing_ends(&mut self, now: Moment) {
        for channel in self.typing.expire(now) {
            self.topics.mark(Topic::Typing(channel));
        }
    }

    /// What a push or an answer left behind is fetched again: a pins panel
    /// or a held queue missing something new, the saved list (once its
    /// fetch on its way is answered), a draft missing updates.
    fn refetch_kept(&mut self, now: Moment) {
        for channel in self.pins.take_stale() {
            self.fetch_pins(channel, now);
        }
        if !self.saved.fetching() && self.saved.take_stale() {
            self.fetch_saved(self.saved.first_page(), now);
        }
        for workspace in self.held_messages.take_stale() {
            self.fetch_held(HeldMessages::first_page(workspace), now);
        }
        for channel in self.drafts.take_behind() {
            self.fetch_draft(channel, now);
        }
    }
}
