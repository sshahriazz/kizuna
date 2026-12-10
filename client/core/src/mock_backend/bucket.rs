//! The posting allowance: a token bucket on the mock's clock, as the
//! server's `send` class limits posts.

use std::time::Duration;

use super::{SEND_BURST, SEND_PER_SECOND};
use crate::time::Moment;

/// A token bucket on the mock's clock (GCRA: the theoretical arrival time),
/// so it stays deterministic.
#[derive(Debug, Default)]
pub(super) struct Bucket {
    tat: Option<Moment>,
}

impl Bucket {
    const EVERY: Duration = Duration::from_millis(1000 / SEND_PER_SECOND as u64);

    fn tolerance() -> Duration {
        Self::EVERY * (SEND_BURST - 1)
    }

    /// Takes one at `now`; `Err(wait)` when over the limit.
    pub(super) fn take(&mut self, now: Moment) -> Result<(), Duration> {
        let tat = self.tat.map_or(now, |t| t.max(now));
        let ahead = tat.saturating_duration_since(now);
        if ahead > Self::tolerance() {
            return Err(ahead - Self::tolerance());
        }
        self.tat = Some(tat + Self::EVERY);
        Ok(())
    }

    /// Full: nothing passes for `for_`.
    pub(super) fn exhaust(&mut self, now: Moment, for_: Duration) {
        self.tat = Some(now + Self::tolerance() + for_);
    }
}
