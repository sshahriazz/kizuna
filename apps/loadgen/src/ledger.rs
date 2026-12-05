//! Did every subscriber get every message, once, in the same order?
//!
//! The **canonical** order of a channel is what the server answered its
//! senders: each acknowledged message with the channel `seq` it got
//! (`MessageSent`). Each subscriber's **receipts** are the messages it
//! heard on that channel, in arrival order. A subscriber is right when its
//! receipts are exactly the canonical list: nothing missing (lost), nothing
//! twice (duplicated), `seq` only rising (in order), and so the same order
//! as every other subscriber of the channel.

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
    /// Deliveries whose `seq` wasn't above the one before.
    pub out_of_order: u64,
    /// Streams whose order differs from the channel's canonical order.
    pub order_mismatches: u64,
    /// Two acknowledged messages with one `seq` in a channel.
    pub seq_collisions: u64,
    /// Messages heard that the server never acknowledged (a send that
    /// failed or got no answer, yet was delivered).
    pub unacknowledged: u64,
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
    for stream in streams {
        let empty = Vec::new();
        let expected = canonical.get(&stream.channel).unwrap_or(&empty);
        v.streams += 1;
        v.expected_deliveries += expected.len() as u64;
        v.deliveries += stream.entries.len() as u64;
        v.out_of_order += stream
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
        let heard: Vec<u64> = stream.entries.iter().map(|e| e.message).collect();
        let wanted: Vec<u64> = expected.iter().map(|e| e.message).collect();
        if heard != wanted {
            v.order_mismatches += 1;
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

    #[test]
    fn identical_complete_streams_are_clean() {
        let streams = [
            Receipts {
                channel: 0,
                entries: vec![e(10, 0), e(11, 1), e(12, 2)],
            },
            Receipts {
                channel: 0,
                entries: vec![e(10, 0), e(11, 1), e(12, 2)],
            },
            Receipts {
                channel: 1,
                entries: vec![e(5, 7)],
            },
        ];
        let v = verify(&acked(), &streams);
        let problems = (
            v.lost,
            v.duplicated,
            v.out_of_order,
            v.order_mismatches,
            v.seq_collisions,
            v.unacknowledged,
        );
        assert_eq!(problems, (0, 0, 0, 0, 0, 0), "{v:?}");
        assert_eq!((v.channels, v.streams), (2, 3));
        assert_eq!((v.expected_deliveries, v.deliveries), (7, 7));
    }

    #[test]
    fn loss_duplicates_and_reordering_are_each_found() {
        let lost = Receipts {
            channel: 0,
            entries: vec![e(10, 0), e(12, 2)],
        };
        let twice = Receipts {
            channel: 0,
            entries: vec![e(10, 0), e(11, 1), e(11, 1), e(12, 2)],
        };
        let swapped = Receipts {
            channel: 0,
            entries: vec![e(11, 1), e(10, 0), e(12, 2)],
        };
        let v = verify(&acked(), &[lost]);
        assert_eq!((v.lost, v.order_mismatches), (1, 1));
        let v = verify(&acked(), &[twice]);
        assert_eq!((v.duplicated, v.out_of_order, v.lost), (1, 1, 0));
        let v = verify(&acked(), &[swapped]);
        assert_eq!((v.out_of_order, v.order_mismatches, v.lost), (1, 1, 0));
    }

    #[test]
    fn unexplained_messages_and_seq_collisions_fail() {
        let extra = Receipts {
            channel: 1,
            entries: vec![e(5, 7), e(6, 99)],
        };
        let v = verify(&acked(), &[extra]);
        assert_eq!(v.unacknowledged, 1);
        let mut acked = acked();
        acked.push((1, e(5, 8)));
        assert_eq!(verify(&acked, &[]).seq_collisions, 1);
    }
}
