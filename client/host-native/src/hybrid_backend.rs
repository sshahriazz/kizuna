//! The live connection with the mock behind it (slice 2.3, owner's
//! decision): until the server has a command, the on-device mock answers
//! it, so no feature goes missing on the way from mock to real.
//!
//! - **The connection is real:** status, round trip, reconnects, update
//!   required, `Welcome` and pushed events come from the [`LiveBackend`];
//!   so does every command the server has (`Ping`; the sessions list and
//!   revoking, slice 3.3; workspaces and invites, 4.1 and 4.2; channels and
//!   categories, 5.1; subscribing, sending messages and profiles, 6.1).
//! - **The rest is the mock's** (`Post`, the sample workspaces' messages,
//!   which never reach a server), but
//!   only while the real connection is up: sent while it isn't, a post is
//!   `Queued` and goes to the mock once it is. The mock's posting limit
//!   (like the server's) still applies, and *Hit the rate limit* still
//!   works; the other Developer → Network faults are the real network's
//!   now, so they don't apply.
//!
//! - **Retry** ([`Backend::resend`], slice 6.3): a command answered with
//!   an error goes again to the side that answered it, under that side's
//!   id, so with the same idempotency key. The most recent
//!   [`FAILED_KEPT`] failures can be sent again.
//!
//! As the server gains commands, they move from [`HybridBackend::routes`]'
//! mock side to the live side, one family at a time.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use tokio::sync::Notify;

use crate::live_backend::LiveBackend;
use kizuna_client_core::backend::{
    Backend, BackendError, Command, CommandId, Event, MockBackend, NOT_RESENT, Simulation, Status,
};
use kizuna_client_core::time::Moment;

/// How many commands answered with an error can be sent again (Retry);
/// older ones are forgotten.
pub const FAILED_KEPT: usize = 256;

/// Which side answers a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Live,
    Mock,
}

/// The real connection, with the mock answering what the server can't yet.
pub struct HybridBackend {
    live: LiveBackend,
    mock: MockBackend,
    next_id: CommandId,
    /// Each side's command ids, to the app's.
    ids: HashMap<(Side, CommandId), CommandId>,
    /// The mock's commands waiting for the real connection, oldest first
    /// (with the mock's id when sent again).
    held: VecDeque<(CommandId, Option<CommandId>, Command)>,
    /// Commands answered with an error, by the app's id: which side, and
    /// its id there (for [`Backend::resend`]); at most [`FAILED_KEPT`].
    failed: BTreeMap<CommandId, (Side, CommandId)>,
    events: Vec<Event>,
}

impl HybridBackend {
    #[must_use]
    pub fn new(live: LiveBackend) -> Self {
        Self {
            live,
            mock: MockBackend::connected(),
            next_id: 1,
            ids: HashMap::new(),
            held: VecDeque::new(),
            failed: BTreeMap::new(),
            events: Vec::new(),
        }
    }

    /// Where `command` goes.
    #[must_use]
    pub fn routes(command: &Command) -> Side {
        match command {
            Command::Ping
            | Command::FetchSessions
            | Command::RevokeSessions(_)
            | Command::FetchMyWorkspaces
            | Command::CreateWorkspace { .. }
            | Command::CreateInvite { .. }
            | Command::FetchInvites { .. }
            | Command::RevokeInvite { .. }
            | Command::AcceptInvite { .. }
            | Command::FetchChannels { .. }
            | Command::CreateChannel { .. }
            | Command::CreateCategory { .. }
            | Command::SubscribeChannels { .. }
            | Command::SendMessage { .. }
            | Command::FetchProfiles { .. }
            | Command::FetchHistory { .. } => Side::Live,
            Command::Post { .. } => Side::Mock,
        }
    }

    /// To the mock: a new command, or `again` (its id there) sent again.
    fn send_to_mock(
        &mut self,
        id: CommandId,
        again: Option<CommandId>,
        command: Command,
        now: Moment,
    ) {
        let inner = match again {
            Some(inner) => {
                self.mock.resend(inner, command, now);
                inner
            }
            None => self.mock.send(command, now),
        };
        self.ids.insert((Side::Mock, inner), id);
    }

    /// The app's id for `side`'s `inner` (forgotten once answered).
    fn app_id(&mut self, side: Side, inner: CommandId, answered: bool) -> Option<CommandId> {
        if answered {
            self.ids.remove(&(side, inner))
        } else {
            self.ids.get(&(side, inner)).copied()
        }
    }

    /// `side`'s answer to `inner`, as the app's; a failure is kept to be
    /// sent again.
    fn answered(
        &mut self,
        side: Side,
        inner: CommandId,
        result: Result<kizuna_client_core::backend::Reply, BackendError>,
        out: &mut Vec<Event>,
    ) {
        let Some(id) = self.app_id(side, inner, true) else {
            return;
        };
        if result.is_err() {
            self.failed.insert(id, (side, inner));
            while self.failed.len() > FAILED_KEPT {
                self.failed.pop_first();
            }
        }
        out.push(Event::Reply(id, result));
    }
}

impl Backend for HybridBackend {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        match Self::routes(&command) {
            Side::Live => {
                let inner = self.live.send(command, now);
                self.ids.insert((Side::Live, inner), id);
            }
            Side::Mock if self.live.status().is_connected() => {
                self.send_to_mock(id, None, command, now);
            }
            Side::Mock => {
                self.held.push_back((id, None, command));
                self.events.push(Event::Queued(id));
            }
        }
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        let Some((side, inner)) = self.failed.remove(&id) else {
            // Unknown, or still on its way (left to its first answer).
            let on_its_way =
                self.ids.values().any(|app| *app == id) || self.held.iter().any(|h| h.0 == id);
            if !on_its_way {
                self.events.push(Event::Reply(
                    id,
                    Err(BackendError::Server(NOT_RESENT.to_owned())),
                ));
            }
            return;
        };
        match side {
            Side::Live => {
                self.ids.insert((Side::Live, inner), id);
                self.live.resend(inner, command, now);
            }
            Side::Mock if self.live.status().is_connected() => {
                self.send_to_mock(id, Some(inner), command, now);
            }
            Side::Mock => {
                self.held.push_back((id, Some(inner), command));
                self.events.push(Event::Queued(id));
            }
        }
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut out = std::mem::take(&mut self.events);
        for event in self.live.poll(now) {
            match event {
                Event::Queued(inner) => {
                    if let Some(id) = self.app_id(Side::Live, inner, false) {
                        out.push(Event::Queued(id));
                    }
                }
                Event::Reply(inner, result) => self.answered(Side::Live, inner, result, &mut out),
                Event::Status(status) => {
                    if status.is_connected() {
                        while let Some((id, again, command)) = self.held.pop_front() {
                            self.send_to_mock(id, again, command, now);
                        }
                    }
                    out.push(Event::Status(status));
                }
                other @ (Event::Welcome(_)
                | Event::UpdateRequired { .. }
                | Event::SignedOut(_)
                | Event::Pushed(_)) => out.push(other),
            }
        }
        for event in self.mock.poll(now) {
            match event {
                Event::Reply(inner, result) => self.answered(Side::Mock, inner, result, &mut out),
                Event::Queued(inner) => {
                    if let Some(id) = self.app_id(Side::Mock, inner, false) {
                        out.push(Event::Queued(id));
                    }
                }
                // The connection is the live one's.
                Event::Status(_)
                | Event::Welcome(_)
                | Event::UpdateRequired { .. }
                | Event::SignedOut(_)
                | Event::Pushed(_) => {}
            }
        }
        out
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.live.status()
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        match simulation {
            Simulation::RateLimit => self.mock.simulate(simulation, now),
            Simulation::Network(_) | Simulation::RestartServer => false,
        }
    }

    fn set_session(&mut self, token: Option<String>) {
        self.live.set_session(token);
    }

    fn retry_now(&mut self, now: Moment) {
        self.live.retry_now(now);
    }

    fn news(&self) -> Option<Arc<Notify>> {
        self.live.news()
    }
}

#[cfg(test)]
#[path = "hybrid_backend_tests.rs"]
mod tests;
