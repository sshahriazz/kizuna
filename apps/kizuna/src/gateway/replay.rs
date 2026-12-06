//! A session's replay buffer (slice 2.4; ADR 035, docs/02 §9.2): every
//! event pushed to a session gets the session's next `session_seq` and is
//! kept here for [`REPLAY_AGE`] or the last [`REPLAY_MAX`] events, whichever
//! is less. A client whose connection dropped comes back with its resume
//! token and the last `session_seq` it got; if the buffer still holds
//! everything after it, the server replays that and the client shows
//! "Resumed". Otherwise it resyncs ([`super::commands`]:
//! `messaging.fetch_channel_deltas`).
//!
//! Payloads are shared (`Arc`), so the buffer holds pointers: 2,000 events
//! cost about 100 KB per session at most, and only for sessions that hear
//! that much in a minute.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::registry::Push;

/// The most events kept per session.
pub const REPLAY_MAX: usize = 2_000;
/// How long an event is kept, and how long a dropped connection's session
/// waits to be resumed.
pub const REPLAY_AGE: Duration = Duration::from_secs(60);

/// An event with its place in the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamped {
    pub seq: u64,
    pub push: Push,
}

/// One session's numbering and recent events.
#[derive(Debug, Default)]
pub struct Replay {
    /// The last `session_seq` given (0: none yet).
    last: u64,
    kept: VecDeque<(Instant, Stamped)>,
}

impl Replay {
    /// Numbers `push` and keeps it; returns it stamped.
    pub fn stamp(&mut self, push: &Push, now: Instant) -> Stamped {
        self.last += 1;
        let stamped = Stamped {
            seq: self.last,
            push: push.clone(),
        };
        self.kept.push_back((now, stamped.clone()));
        self.trim(now);
        stamped
    }

    /// Lets go of what is older than [`REPLAY_AGE`] or past [`REPLAY_MAX`].
    pub fn trim(&mut self, now: Instant) {
        while self.kept.len() > REPLAY_MAX {
            self.kept.pop_front();
        }
        while self
            .kept
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) > REPLAY_AGE)
        {
            self.kept.pop_front();
        }
    }

    /// The last `session_seq` given.
    #[cfg(test)]
    #[must_use]
    pub fn last(&self) -> u64 {
        self.last
    }

    /// Everything after `seen` (the last `session_seq` the client got), if
    /// the buffer still holds all of it; `None` when some of it is gone
    /// (or `seen` is ahead of anything given: not this session's).
    #[must_use]
    pub fn after(&self, seen: u64, now: Instant) -> Option<Vec<Stamped>> {
        if seen > self.last {
            return None;
        }
        let fresh = |at: &Instant| now.saturating_duration_since(*at) <= REPLAY_AGE;
        let missing: Vec<&(Instant, Stamped)> =
            self.kept.iter().filter(|(_, s)| s.seq > seen).collect();
        let complete = missing.len() as u64 == self.last - seen;
        (complete && missing.iter().all(|(at, _)| fresh(at)))
            .then(|| missing.into_iter().map(|(_, s)| s.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn push(n: u8) -> Push {
        Push {
            kind: "test.event",
            payload: Arc::from(&[n][..]),
            at: None,
        }
    }

    #[test]
    fn events_are_numbered_from_one_and_replayed_after_what_was_seen() {
        let now = Instant::now();
        let mut r = Replay::default();
        for n in 1..=5 {
            assert_eq!(r.stamp(&push(n), now).seq, u64::from(n));
        }
        let seqs = |v: Option<Vec<Stamped>>| v.map(|v| v.iter().map(|s| s.seq).collect::<Vec<_>>());
        assert_eq!(seqs(r.after(2, now)), Some(vec![3, 4, 5]));
        assert_eq!(
            seqs(r.after(5, now)),
            Some(vec![]),
            "caught up: nothing to replay"
        );
        assert_eq!(seqs(r.after(0, now)), Some(vec![1, 2, 3, 4, 5]));
        assert_eq!(r.after(6, now), None, "ahead of the session: not ours");
    }

    #[test]
    fn what_fell_out_of_the_buffer_cant_be_replayed() {
        let start = Instant::now();
        let mut r = Replay::default();
        for n in 0..=REPLAY_MAX {
            r.stamp(&push((n % 250) as u8), start);
        }
        let last = r.last();
        assert_eq!(last, REPLAY_MAX as u64 + 1);
        assert_eq!(r.after(0, start), None, "the first fell out");
        assert_eq!(r.after(1, start).map(|v| v.len()), Some(REPLAY_MAX));
        // A minute later, everything is too old.
        let later = start + REPLAY_AGE + Duration::from_secs(1);
        assert_eq!(r.after(last - 1, later), None);
        r.trim(later);
        assert_eq!(r.after(last, later), Some(vec![]), "nothing missed is fine");
        assert_eq!(r.stamp(&push(1), later).seq, last + 1, "numbering goes on");
    }
}
