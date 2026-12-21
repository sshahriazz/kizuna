//! After each poll's events: send what the stores want (history pages,
//! the names of new authors, the presence set), and turn what they say changed into topics
//! and notices.

use kizuna_client_core::backend::Moment;
use kizuna_client_store::NOT_SENT;

use crate::{Engine, Notice, Topic, requests};

impl Engine {
    pub(crate) fn settle(&mut self, now: Moment) {
        let pages = self.messages.take_pages();
        // Messages wanted on their own (a thread's root nothing loaded has).
        let singles = self.messages.take_singles();
        // Nobody to fetch for (signed out, or the simulation): dropped.
        if self.signed_in_live() {
            for (channel, page, anchor) in pages {
                let id = self.send(requests::history(channel, anchor), now);
                self.messages.asked_page(id, channel, page);
                // Loading shows.
                self.messages.mark_changed(channel);
            }
            for (channel, message) in singles {
                let id = self.send(requests::one_message(channel, message), now);
                self.messages.asked_single(id, channel, message);
            }
        }
        for author in self.messages.take_authors() {
            self.people.want(author);
        }
        for (channel, added) in self.messages.take_changed() {
            self.topics.mark(Topic::Messages(channel));
            if !added.is_empty() {
                self.notices.push(Notice::Arrived { channel, added });
            }
        }
        for (channel, local, id) in self.messages.take_sent() {
            self.notices.push(Notice::Sent { channel, local, id });
        }
        // Heard once however many failed together (a send refused for
        // going too fast too: it was given up on).
        if !self.messages.take_failed().is_empty() {
            self.announce(NOT_SENT, false);
        }
        for channel in self.messages.take_heads() {
            self.topics.mark(Topic::Head(channel));
        }
        // Notifications in threads not known yet: where they are is looked for.
        if self
            .topics
            .changed(|t| matches!(t, Topic::Inbox | Topic::Dms | Topic::Channels(_)))
        {
            self.want_threads();
        }
        self.look_up_threads(now);
        let batches = self.people.take_batches();
        if !batches.is_empty() {
            // Their names are on their way.
            self.topics.mark(Topic::People);
        }
        for ids in batches {
            let id = self.send(requests::profiles(ids.clone()), now);
            self.people.asked(id, ids);
        }
        // Whose presence shows, if that changed (or reconnected).
        self.subscribe_presence(now);
        // The read marks due go together.
        self.send_marks(now);
    }
}
