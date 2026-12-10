//! Gaps (O1; docs/02 §9.2): a window at the newest whose run stops short
//! of its channel's newest seq (a message missing in the middle, or the
//! newest not arrived). A channel's events can reach the app out of order,
//! so a gap isn't a loss yet: the heartbeat's heads say how far each
//! subscribed channel is ([`Messages::heartbeat`]), and the engine asks for
//! just the channels whose gap outlasts them ([`Messages::gap_cursors`],
//! [`Messages::asked_fill`]): one resync request for those, answered as a
//! resync is, or by pages if it fails. A channel the fill doesn't bring
//! (refused: no longer seen; or nothing past the cursor) isn't asked
//! again until a head passes the one it was asked for (refused: until the
//! next full resync).

use std::collections::BTreeSet;

use kizuna_client_core::backend::{
    BackendError, ChannelCursor, ChannelId, CommandId, MessagingReply, Reply, messages,
};

use super::Messages;

impl Messages {
    /// The heartbeat's heads, each channel's newest seq: each window
    /// learns it. The channels whose run a head shows short, sorted.
    pub fn heartbeat(&mut self, heads: &[(ChannelId, u64)]) -> Vec<ChannelId> {
        for (channel, seq) in heads {
            if let Some(w) = self.windows.get_mut(channel) {
                w.last_seq = w.last_seq.max(*seq);
            }
        }
        let short: BTreeSet<ChannelId> = heads
            .iter()
            .filter(|(channel, seq)| {
                self.windows.get(channel).is_some_and(|w| *seq > w.hi) && self.gap(*channel)
            })
            .map(|(channel, _)| *channel)
            .collect();
        short.into_iter().collect()
    }

    /// The channels with a gap now. None while a resync is on its way (it
    /// brings every channel), nor one being filled or loading its newer
    /// side.
    #[must_use]
    pub fn gaps(&self) -> BTreeSet<ChannelId> {
        self.windows
            .keys()
            .filter(|channel| self.gap(**channel))
            .copied()
            .collect()
    }

    /// Cursors asking what came after each of `channels`' run (open: what
    /// changed too); at most [`messages::SUBSCRIBE_MAX`], as the server
    /// takes open cursors.
    #[must_use]
    pub fn gap_cursors(&self, channels: &[ChannelId]) -> Vec<ChannelCursor> {
        channels
            .iter()
            .filter_map(|channel| {
                let w = self.windows.get(channel).filter(|w| w.loaded)?;
                Some(ChannelCursor {
                    channel: *channel,
                    last_seq: w.hi,
                    open: true,
                })
            })
            .take(messages::SUBSCRIBE_MAX)
            .collect()
    }

    /// Filling the gaps of `cursors`' channels, as request `id`: each
    /// with the head it was asked for.
    pub fn asked_fill(&mut self, id: CommandId, cursors: &[ChannelCursor]) {
        let asked = cursors
            .iter()
            .map(|c| {
                let head = self.windows.get(&c.channel).map_or(0, |w| w.last_seq);
                (c.channel, head)
            })
            .collect();
        self.filling.insert(id, asked);
    }

    /// A fill answered: what came, as a resync brings it, and each channel
    /// asked is filled up to the head it was asked for (refused: for
    /// good, while its window stays); failed (or answered with anything
    /// but deltas), those channels catch up by pages.
    pub(super) fn filled(
        &mut self,
        asked: &[(ChannelId, u64)],
        result: &Result<Reply, BackendError>,
    ) {
        match result {
            Ok(Reply::Messaging(MessagingReply::Deltas(deltas))) => {
                self.resynced(deltas);
                for (channel, head) in asked {
                    let to = if deltas.refused.contains(channel) {
                        u64::MAX
                    } else {
                        *head
                    };
                    self.filled_to.insert(*channel, to);
                }
            }
            // Failed, or an answer that isn't deltas: by pages.
            _ => {
                for (channel, _) in asked {
                    self.catch_up(*channel);
                }
            }
        }
    }

    fn gap(&self, channel: ChannelId) -> bool {
        let asked = |w: &super::Window| {
            self.filled_to
                .get(&channel)
                .is_some_and(|to| w.last_seq <= *to)
        };
        self.resyncing.is_none()
            && !self
                .filling
                .values()
                .any(|asked| asked.iter().any(|(c, _)| *c == channel))
            && self
                .windows
                .get(&channel)
                .is_some_and(|w| w.behind() && !asked(w))
    }
}
