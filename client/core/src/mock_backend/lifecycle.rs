//! The app's lifecycle, acted out (plan step C5.2), as the live connection
//! does it: asleep, the connection goes and nothing tries to come back;
//! awake, it connects at once, the backoff starting over; a network
//! change makes one waiting to reconnect try at once. A simulated
//! connection never dies unseen, so a check of an open one always passes.

use super::{CONNECT, MockBackend, Network};
use crate::backend::{Lifecycle, Status};
use crate::time::Moment;

impl MockBackend {
    /// [`crate::backend::Backend::lifecycle`] for the simulation.
    pub(super) fn live_through(&mut self, change: Lifecycle, now: Moment) {
        match (change, self.status) {
            (Lifecycle::Suspend, Status::Suspended) => {}
            (Lifecycle::Suspend, _) => {
                self.connect_at = None;
                // What was on its way goes again once awake.
                self.drop_in_flight(now);
                self.set_status(Status::Suspended);
            }
            (Lifecycle::Resume, Status::Suspended | Status::Reconnecting { .. })
            | (Lifecycle::NetworkChanged, Status::Reconnecting { .. }) => self.reconnect_now(now),
            // Connected: the check passes. Connecting: under way. Offline:
            // the simulated network is still off. Asleep: only waking
            // connects.
            (Lifecycle::Resume | Lifecycle::NetworkChanged, _) => {}
        }
    }

    /// A fresh attempt now: up [`CONNECT`] later, or failing at once
    /// (backing off from the first attempt) while the server is down.
    fn reconnect_now(&mut self, now: Moment) {
        if self.network == Network::Offline {
            self.set_status(Status::Offline);
        } else if self.down_until.is_some_and(|until| until > now) {
            self.set_status(Status::Reconnecting {
                attempt: 1,
                retry_at: now + Self::backoff(1),
            });
        } else {
            self.connect_at = Some(now + CONNECT);
            self.set_status(Status::Connecting);
        }
    }
}
