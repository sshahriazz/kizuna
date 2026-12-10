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

use kizuna_client_core::backend::{Lifecycle, Moment};

use crate::{Engine, Outcome};

impl Engine {
    /// [`crate::Intent::Lifecycle`].
    pub(crate) fn lifecycle(&mut self, change: Lifecycle, now: Moment) -> Outcome {
        match change {
            // Asleep already; or nothing to check while asleep (waking
            // connects anyway).
            Lifecycle::Suspend | Lifecycle::NetworkChanged if self.suspended => {
                return Outcome::Unchanged;
            }
            Lifecycle::Suspend => self.suspended = true,
            Lifecycle::Resume => self.suspended = false,
            Lifecycle::NetworkChanged => {}
        }
        self.backend.lifecycle(change, now);
        Outcome::Done
    }

    /// The app sleeps ([`Lifecycle::Suspend`], until it wakes or Retry):
    /// nothing is timed.
    #[must_use]
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }
}
