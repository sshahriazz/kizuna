//! Did every subscriber get every message, once, in the same order?
//!
//! The **canonical** list of a channel is what the server answered its
//! senders: each acknowledged message with the channel `seq` it got
//! (`MessageSent`); `seq` is the order (ADR 031). Each subscriber's
//! **receipts** are the messages it heard on that channel, in arrival
//! order. The checks:
//!
//! - **lost**: an acknowledged message a subscriber never heard;
//! - **duplicated**: one heard twice;
//! - **seq collisions**: two acknowledged messages with one `seq`;
//! - **unacknowledged**: heard, but never acknowledged to its sender;
//! - **disagreeing**: a subscriber that heard the channel's messages in
//!   another order than its other subscribers did;
//! - **arrived out of seq** (reported, not judged): a delivery after one
//!   with a higher `seq`. Apps order by `seq`, so what they show is the
//!   same; but such an arrival looks like a gap until the lower one comes.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

/// One message, as a channel orders it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The channel's sequence number.
    pub seq: u64,
    /// loadgen's number for the message (in its body).
    pub message: u64,
}

/// What one subscriber heard on one channel, in arrival order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipts {
    pub channel: usize,
    pub entries: Vec<Entry>,
}

/// The verdict over every channel and subscriber.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Verdict {
    /// Channels that carried messages.
    pub channels: usize,
    /// Subscriber × channel streams checked.
    pub streams: usize,
    /// Messages acknowledged by the server.
    pub acknowledged: u64,
    /// Deliveries expected (each acknowledged message × its subscribers).
    pub expected_deliveries: u64,
    /// Deliveries seen.
    pub deliveries: u64,
    /// Acknowledged messages a subscriber never heard.
    pub lost: u64,
    /// Messages a subscriber heard more than once.
    pub duplicated: u64,
    /// Two acknowledged messages with one `seq` in a channel.
    pub seq_collisions: u64,
    /// Messages heard that the server never acknowledged (a send that
    /// failed or got no answer, yet was delivered).
    pub unacknowledged: u64,
    /// Streams whose arrival order differs from the channel's other
    /// subscribers' (compared over the messages both heard).
    pub disagreeing: u64,
    /// Deliveries that came after one with a higher `seq` (not judged).
    pub arrived_out_of_seq: u64,
}

/// `a` restricted to the messages `b` has too.
fn common(a: &[u64], b: &HashSet<u64>) -> Vec<u64> {
    a.iter().copied().filter(|m| b.contains(m)).collect()
}

/// Checks `streams` (each subscriber's receipts per channel) against
/// `acknowledged` (channel, entry) from the senders' replies.
#[must_use]
pub fn verify(acknowledged: &[(usize, Entry)], streams: &[Receipts]) -> Verdict {
    let mut canonical: HashMap<usize, Vec<Entry>> = HashMap::new();
    for &(channel, entry) in acknowledged {
        canonical.entry(channel).or_default().push(entry);
    }
    let mut v = Verdict {
        acknowledged: acknowledged.len() as u64,
        ..Verdict::default()
    };
    for list in canonical.values_mut() {
        list.sort_by_key(|e| (e.seq, e.message));
        v.seq_collisions += list.windows(2).filter(|w| w[0].seq == w[1].seq).count() as u64;
    }
    v.channels = canonical.len();
    let mut by_channel: HashMap<usize, Vec<&Receipts>> = HashMap::new();
    for stream in streams {
        by_channel.entry(stream.channel).or_default().push(stream);
        let empty = Vec::new();
        let expected = canonical.get(&stream.channel).unwrap_or(&empty);
        v.streams += 1;
        v.expected_deliveries += expected.len() as u64;
        v.deliveries += stream.entries.len() as u64;
        v.arrived_out_of_seq += stream
            .entries
            .windows(2)
            .filter(|w| w[1].seq <= w[0].seq)
            .count() as u64;
        let mut seen = HashSet::with_capacity(stream.entries.len());
        for e in &stream.entries {
            if !seen.insert(e.message) {
                v.duplicated += 1;
            }
        }
        let known: HashSet<u64> = expected.iter().map(|e| e.message).collect();
        v.lost += expected
            .iter()
            .filter(|e| !seen.contains(&e.message))
            .count() as u64;
        v.unacknowledged += seen.iter().filter(|m| !known.contains(m)).count() as u64;
    }
    // Each channel's fullest stream is the reference the others agree with.
    for list in by_channel.values() {
        let Some(reference) = list.iter().max_by_key(|s| s.entries.len()) else {
            continue;
        };
        let order: Vec<u64> = reference.entries.iter().map(|e| e.message).collect();
        let in_reference: HashSet<u64> = order.iter().copied().collect();
        for stream in list {
            let heard: Vec<u64> = stream.entries.iter().map(|e| e.message).collect();
            let set: HashSet<u64> = heard.iter().copied().collect();
            if common(&heard, &in_reference) != common(&order, &set) {
                v.disagreeing += 1;
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(seq: u64, message: u64) -> Entry {
        Entry { seq, message }
    }

    fn acked() -> Vec<(usize, Entry)> {
        // Acknowledgements arrive in any order; seq orders them.
        vec![(0, e(12, 2)), (0, e(10, 0)), (0, e(11, 1)), (1, e(5, 7))]
    }

    fn stream(channel: usize, entries: &[(u64, u64)]) -> Receipts {
        Receipts {
            channel,
            entries: entries.iter().map(|&(s, m)| e(s, m)).collect(),
        }
    }

    #[test]
    fn identical_complete_streams_are_clean() {
        let streams = [
            stream(0, &[(10, 0), (11, 1), (12, 2)]),
            stream(0, &[(10, 0), (11, 1), (12, 2)]),
            stream(1, &[(5, 7)]),
        ];
        let v = verify(&acked(), &streams);
        let problems = (
            v.lost,
            v.duplicated,
            v.seq_collisions,
            v.unacknowledged,
            v.disagreeing,
            v.arrived_out_of_seq,
        );
        assert_eq!(problems, (0, 0, 0, 0, 0, 0), "{v:?}");
        assert_eq!((v.channels, v.streams), (2, 3));
        assert_eq!((v.expected_deliveries, v.deliveries), (7, 7));
    }

    #[test]
    fn loss_and_duplicates_are_found() {
        let lost = stream(0, &[(10, 0), (12, 2)]);
        let twice = stream(0, &[(10, 0), (11, 1), (11, 1), (12, 2)]);
        let v = verify(&acked(), &[lost]);
        assert_eq!((v.lost, v.disagreeing), (1, 0), "a gap is no disagreement");
        let v = verify(&acked(), &[twice]);
        assert_eq!((v.duplicated, v.lost), (1, 0));
    }

    #[test]
    fn the_same_late_arrival_everywhere_is_agreement() {
        // The server published seq 11 before 10: everyone heard it so.
        let late = [(11, 1), (10, 0), (12, 2)];
        let v = verify(&acked(), &[stream(0, &late), stream(0, &late)]);
        assert_eq!((v.arrived_out_of_seq, v.disagreeing, v.lost), (2, 0, 0));
    }

    #[test]
    fn subscribers_hearing_different_orders_disagree() {
        let a = stream(0, &[(10, 0), (11, 1), (12, 2)]);
        let b = stream(0, &[(11, 1), (10, 0), (12, 2)]);
        let c = stream(0, &[(10, 0), (11, 1), (12, 2)]);
        let v = verify(&acked(), &[a, b, c]);
        assert_eq!(v.disagreeing, 1);
    }

    #[test]
    fn unexplained_messages_and_seq_collisions_fail() {
        let extra = stream(1, &[(5, 7), (6, 99)]);
        let v = verify(&acked(), &[extra]);
        assert_eq!(v.unacknowledged, 1);
        let mut acked = acked();
        acked.push((1, e(5, 8)));
        assert_eq!(verify(&acked, &[]).seq_collisions, 1);
    }
}
