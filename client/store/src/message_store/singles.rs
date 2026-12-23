//! One message fetched on its own (G13): a thread's root that no window,
//! quoted original or inbox row has (the thread opened from a notification
//! in a channel that isn't open). It is asked for once at a time
//! (`messaging.fetch_history` around its id, one message) and kept with
//! the originals replies quote ([`Messages::quoted`]), the thread under it
//! with the others ([`Messages::thread`]), so a thread's panel shows its
//! root and its reply count.
//!
//! **Failures.** A root the server says isn't there (or not yours to read)
//! is remembered as gone, never asked for again. Any other failure (the
//! connection dropped, the server busy) is remembered as failed until it is
//! asked for again (Try again) or the connection comes back
//! ([`Messages::reconnected`]), when it may be wanted anew.

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, ErrorCode, MessageId, MessagingReply, Reply, ServerCode,
};

use super::Messages;

/// How a message asked for on its own stands, while it isn't loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Single {
    /// Wanted, or on its way.
    Asking,
    /// The last ask failed (it may be wanted again).
    Failed,
    /// The server says it isn't there, or not yours to read.
    Gone,
}

impl Messages {
    /// Whether `message` is loaded: in `channel`'s window, or kept as an
    /// original (quoted, or fetched on its own).
    fn has_message(&self, channel: ChannelId, message: MessageId) -> bool {
        self.quoted.contains_key(&message)
            || self
                .windows
                .get(&channel)
                .is_some_and(|w| w.messages.iter().any(|m| m.id == message))
    }

    /// How `message`, asked for on its own, stands (`None`: never asked
    /// for, or loaded).
    #[must_use]
    pub fn single(&self, message: MessageId) -> Option<Single> {
        if self.wanted_singles.iter().any(|(_, m)| *m == message)
            || self.singles.values().any(|(_, m)| *m == message)
        {
            return Some(Single::Asking);
        }
        self.single_ends.get(&message).map(|(_, end)| *end)
    }

    /// Wants `message` of `channel` on its own; false if it is loaded,
    /// gone, or wanted or on its way already. A failed one is asked again.
    pub fn want_message(&mut self, channel: ChannelId, message: MessageId) -> bool {
        if self.has_message(channel, message)
            || matches!(self.single(message), Some(Single::Asking | Single::Gone))
        {
            return false;
        }
        self.single_ends.remove(&message);
        self.wanted_singles.push((channel, message));
        self.changed.entry(channel).or_default();
        true
    }

    /// The messages wanted on their own since last asked (send each and say
    /// so with [`Messages::asked_single`]; one not sent may be wanted again).
    pub fn take_singles(&mut self) -> Vec<(ChannelId, MessageId)> {
        std::mem::take(&mut self.wanted_singles)
    }

    /// `message` of `channel` is on its way as command `id`.
    pub fn asked_single(&mut self, id: CommandId, channel: ChannelId, message: MessageId) {
        self.singles.insert(id, (channel, message));
    }

    /// The connection is back: the failed ones may be wanted again (their
    /// readers look again and ask).
    pub(super) fn singles_reconnected(&mut self) {
        let failed: Vec<(MessageId, ChannelId)> = self
            .single_ends
            .iter()
            .filter(|(_, (_, end))| *end == Single::Failed)
            .map(|(message, (channel, _))| (*message, *channel))
            .collect();
        for (message, channel) in failed {
            self.single_ends.remove(&message);
            self.changed.entry(channel).or_default();
        }
    }

    /// The answer for `message` of `channel`: kept with what came with it
    /// (the thread under it, the original it quotes, its people). The server
    /// saying it isn't there (or can't be read) keeps it as gone; any other
    /// failure as failed.
    pub(super) fn single_answered(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        result: &Result<Reply, BackendError>,
    ) {
        // Its readers look again, whatever came.
        self.changed.entry(channel).or_default();
        let page = match result {
            Ok(Reply::Messaging(MessagingReply::History(page))) => page,
            Ok(_) => {
                self.single_ends.insert(message, (channel, Single::Failed));
                return;
            }
            Err(error) => {
                let gone = matches!(
                    error.code(),
                    Some(ServerCode::Known(
                        ErrorCode::NotFound | ErrorCode::Forbidden
                    ))
                );
                let end = if gone { Single::Gone } else { Single::Failed };
                self.single_ends.insert(message, (channel, end));
                return;
            }
        };
        let Some(found) = page.messages.iter().find(|m| m.id == message) else {
            // Around its id, and it isn't there: deleted for good.
            self.single_ends.insert(message, (channel, Single::Gone));
            return;
        };
        self.authors.extend(found.people());
        self.quoted.insert(message, found.clone());
        self.keep_context(page);
    }
}
