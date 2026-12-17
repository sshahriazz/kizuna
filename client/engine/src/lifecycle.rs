//! The computer sleeping and waking, and a new network (plan step C5.2):
//! [`crate::Intent::Lifecycle`], which the host sends when the OS says.
//!
//! The connection does the work (its `Backend::lifecycle`): asleep, it
//! lets the socket go and makes no attempts, and says
//! [`kizuna_client_core::backend::Status::Suspended`], which is quiet (no
//! announcement, no banner); awake, it connects at once, the backoff
//! starting over, and the `Welcome` says how it catches up (`resume`):
//! within the server's minute the session resumes (what was missed is
//! replayed, nothing fetched again); past it, it resyncs (subscriptions,
//! lists, one round trip from where each channel is); a new network
//! checks an open connection. Here the engine stops its own
//! timers while asleep ([`crate::Engine::next_wake`] is `None`), so a
//! sleeping app never wakes itself; waking polls, and what came due
//! meanwhile happens then.

use kizuna_client_core::backend::{Lifecycle, Moment, Simulation};

use crate::{Engine, Outcome, Topic};

impl Engine {
    /// [`crate::Intent::Lifecycle`].
    pub(crate) fn lifecycle(&mut self, change: Lifecycle, now: Moment) -> Outcome {
        match change {
            // Asleep already; or nothing to check while asleep (waking
            // connects anyway).
            Lifecycle::Suspend | Lifecycle::NetworkChanged if self.suspended => {
                return Outcome::Unchanged;
            }
            Lifecycle::Suspend => {
                self.suspended = true;
                // Nothing is timed asleep: what changed is kept now (O5).
                self.keep_snapshots_now();
            }
            Lifecycle::Resume => self.suspended = false,
            Lifecycle::NetworkChanged => {}
        }
        self.backend.lifecycle(change, now);
        Outcome::Done
    }

    /// Developer → Network ([`crate::Intent::Simulate`]).
    pub(crate) fn simulate(&mut self, simulation: Simulation, now: Moment) -> Outcome {
        if !self.backend.simulate(simulation, now) {
            return Outcome::Unchanged;
        }
        if let Simulation::Network(network) = simulation
            && network != self.network
        {
            self.network = network;
            self.topics.mark(Topic::Connection);
        }
        Outcome::Done
    }

    /// The app sleeps ([`Lifecycle::Suspend`], until it wakes or Retry):
    /// nothing is timed.
    #[must_use]
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }
}
