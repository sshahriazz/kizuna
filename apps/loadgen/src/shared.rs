//! What every session task of one run shares: the clock, a slot per
//! message (when it was sent, and how many subscribers still wait for it),
//! the latency histograms and the counters.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::stats::Latencies;

/// One message loadgen sends.
#[derive(Default)]
pub struct Slot {
    /// Nanoseconds after the start when it went out, plus one (0: not yet).
    sent: AtomicU64,
    /// Subscribers that haven't heard it yet.
    waiting: AtomicU32,
    /// The slowest delivery so far, in nanoseconds.
    slowest: AtomicU64,
}

/// Counted while the run goes.
#[derive(Default)]
pub struct Counters {
    /// Sends handed to a session (it sends them in turn).
    pub queued: AtomicU64,
    pub connected: AtomicU64,
    pub subscribed: AtomicU64,
    /// Connections that failed to open, say hello or subscribe.
    pub failed: AtomicU64,
    /// Connections that closed (or were told to go) before the end.
    pub dropped: AtomicU64,
    pub sent: AtomicU64,
    pub acknowledged: AtomicU64,
    /// Sends the server refused (by error code: [`Shared::errors`]).
    pub refused: AtomicU64,
    /// Sends loadgen couldn't hand to a session in time (it's the
    /// bottleneck, not the server).
    pub backlogged: AtomicU64,
    /// Deliveries expected so far (each sent message × its subscribers).
    pub expected: AtomicU64,
    /// Our messages heard.
    pub delivered: AtomicU64,
    /// `channel_head_advanced` events heard.
    pub heads: AtomicU64,
}

/// Shared by every task of a run.
pub struct Shared {
    pub start: Instant,
    /// This run's tag, in every body (`lg <tag> <n>`).
    pub tag: String,
    pub slots: Vec<Slot>,
    /// Send → each subscriber's `message_posted`.
    pub delivery: Latencies,
    /// Send → the last subscriber's `message_posted`.
    pub fanout: Latencies,
    /// Send → the sender's `MessageSent` reply.
    pub ack: Latencies,
    pub counters: Counters,
    errors: Mutex<BTreeMap<String, u64>>,
}

impl Shared {
    #[must_use]
    pub fn new(tag: String, messages: usize) -> Self {
        Self {
            start: Instant::now(),
            tag,
            slots: (0..messages).map(|_| Slot::default()).collect(),
            delivery: Latencies::default(),
            fanout: Latencies::default(),
            ack: Latencies::default(),
            counters: Counters::default(),
            errors: Mutex::new(BTreeMap::new()),
        }
    }

    fn now_ns(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }

    /// The body of message `n`.
    #[must_use]
    pub fn body(&self, n: u64) -> String {
        format!("lg {} {n}", self.tag)
    }

    /// The message number in `body`, if it is one of this run's.
    #[must_use]
    pub fn message_of(&self, body: &str) -> Option<u64> {
        let mut words = body.split(' ');
        match (words.next(), words.next(), words.next(), words.next()) {
            (Some("lg"), Some(tag), Some(n), None) if tag == self.tag => n.parse().ok(),
            // With a mention (7.4).
            (Some("lg"), Some(tag), Some(n), Some(m))
                if tag == self.tag && m.starts_with("<@") && words.next().is_none() =>
            {
                n.parse().ok()
            }
            _ => None,
        }
    }

    /// Message `n` goes out now, to `subscribers` listeners.
    pub fn sending(&self, n: u64, subscribers: u32) {
        let Some(slot) = usize::try_from(n).ok().and_then(|i| self.slots.get(i)) else {
            return;
        };
        slot.waiting.store(subscribers, Ordering::Relaxed);
        slot.sent.store(self.now_ns() + 1, Ordering::Release);
        self.counters.sent.fetch_add(1, Ordering::Relaxed);
        self.counters
            .expected
            .fetch_add(u64::from(subscribers), Ordering::Relaxed);
    }

    /// Session `index` heard message `n`: its latency is recorded.
    pub fn heard(&self, index: usize, n: u64) {
        self.counters.delivered.fetch_add(1, Ordering::Relaxed);
        let Some(slot) = usize::try_from(n).ok().and_then(|i| self.slots.get(i)) else {
            return;
        };
        let sent = slot.sent.load(Ordering::Acquire);
        if sent == 0 {
            return;
        }
        let latency = self.now_ns().saturating_sub(sent - 1);
        self.delivery.record(index, Duration::from_nanos(latency));
        slot.slowest.fetch_max(latency, Ordering::Relaxed);
        let last = slot
            .waiting
            .try_update(Ordering::AcqRel, Ordering::Acquire, |w| w.checked_sub(1))
            .is_ok_and(|before| before == 1);
        if last {
            let slowest = slot.slowest.load(Ordering::Relaxed);
            self.fanout.record(index, Duration::from_nanos(slowest));
        }
    }

    /// Session `index` caught up on message `n` from history (soak): it
    /// counts as delivered, but its time isn't a live delivery's latency,
    /// so neither histogram records it.
    pub fn caught_up(&self, n: u64) {
        self.counters.delivered.fetch_add(1, Ordering::Relaxed);
        if let Some(slot) = usize::try_from(n).ok().and_then(|i| self.slots.get(i)) {
            let _ = slot
                .waiting
                .try_update(Ordering::AcqRel, Ordering::Acquire, |w| w.checked_sub(1));
        }
    }

    /// A send failed with `code`.
    pub fn refused(&self, code: &str) {
        self.counters.refused.fetch_add(1, Ordering::Relaxed);
        *self
            .errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(code.to_owned())
            .or_default() += 1;
    }

    /// Refused sends by error code.
    #[must_use]
    pub fn errors(&self) -> BTreeMap<String, u64> {
        self.errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every queued message sent, heard by every subscriber, and answered.
    #[must_use]
    pub fn settled(&self) -> bool {
        let c = &self.counters;
        c.sent.load(Ordering::Relaxed) >= c.queued.load(Ordering::Relaxed)
            && c.delivered.load(Ordering::Relaxed) >= c.expected.load(Ordering::Relaxed)
            && c.acknowledged.load(Ordering::Relaxed) + c.refused.load(Ordering::Relaxed)
                >= c.sent.load(Ordering::Relaxed)
    }
}

/// The counters, as reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub connected: u64,
    pub subscribed: u64,
    pub failed: u64,
    pub dropped: u64,
    pub sent: u64,
    pub acknowledged: u64,
    pub refused: u64,
    pub backlogged: u64,
    pub expected_deliveries: u64,
    pub deliveries: u64,
    pub heads: u64,
    /// Refused sends by error code.
    pub errors: BTreeMap<String, u64>,
}

impl Shared {
    #[must_use]
    pub fn counts(&self) -> Counts {
        let c = &self.counters;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        Counts {
            connected: get(&c.connected),
            subscribed: get(&c.subscribed),
            failed: get(&c.failed),
            dropped: get(&c.dropped),
            sent: get(&c.sent),
            acknowledged: get(&c.acknowledged),
            refused: get(&c.refused),
            backlogged: get(&c.backlogged),
            expected_deliveries: get(&c.expected),
            deliveries: get(&c.delivered),
            heads: get(&c.heads),
            errors: self.errors(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_carry_the_run_and_the_number() {
        let s = Shared::new("ab12".into(), 4);
        assert_eq!(s.message_of(&s.body(3)), Some(3));
        assert_eq!(s.message_of("lg zz99 3"), None, "another run's");
        assert_eq!(s.message_of("lg ab12 3 extra"), None);
        assert_eq!(s.message_of("lg ab12 3 <@x>"), Some(3), "with a mention");
        assert_eq!(s.message_of("lg ab12 3 <@x> more"), None);
        assert_eq!(s.message_of("hello"), None);
    }

    #[test]
    fn the_last_subscriber_completes_the_fanout() {
        let s = Shared::new("t".into(), 2);
        s.counters.queued.fetch_add(2, Ordering::Relaxed);
        s.sending(0, 2);
        assert!(!s.settled());
        s.heard(0, 0);
        assert_eq!(s.fanout.merged().len(), 0);
        s.heard(1, 0);
        assert_eq!(s.fanout.merged().len(), 1);
        s.heard(2, 0); // a duplicate: counted, never below zero
        assert_eq!(s.fanout.merged().len(), 1);
        assert_eq!(s.delivery.merged().len(), 3);
        s.counters.acknowledged.fetch_add(1, Ordering::Relaxed);
        assert!(!s.settled(), "the second queued send hasn't gone out");
        s.sending(1, 0);
        s.counters.acknowledged.fetch_add(1, Ordering::Relaxed);
        assert!(s.settled());
        s.heard(0, 99); // out of range: counted only
        let delivered = s.counts().deliveries;
        s.caught_up(1); // by catch-up: delivered, no latency
        assert_eq!(s.counts().deliveries, delivered + 1);
        assert_eq!(s.delivery.merged().len(), 3);
        s.refused("RATE_LIMITED");
        assert_eq!(s.counts().errors.get("RATE_LIMITED"), Some(&1));
    }
}
