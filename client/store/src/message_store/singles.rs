//! One message fetched on its own (G13): a thread's root that no window,
//! quoted original or inbox row has (the thread opened from a notification
//! in a channel that isn't open). It is asked for once
//! (`messaging.fetch_history` around its id, one message) and kept with
//! the originals replies quote ([`Messages::quoted`]), the thread under it
//! with the others ([`Messages::thread`]), so a thread's panel shows its
//! root and its reply count.

use kizuna_client_core::backend::{
    BackendError, ChannelId, CommandId, MessageId, MessagingReply, Reply,
};

use super::Messages;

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

    /// Wants `message` of `channel` on its own; false if it is loaded, or
    /// wanted or on its way already.
    pub fn want_message(&mut self, channel: ChannelId, message: MessageId) -> bool {
        let entry = (channel, message);
        if self.has_message(channel, message)
            || self.wanted_singles.contains(&entry)
            || self.singles.values().any(|asked| *asked == entry)
        {
            return false;
        }
        self.wanted_singles.push(entry);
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

    /// The answer for `message` of `channel`: kept with what came with it
    /// (the thread under it, the original it quotes, its people). A failure
    /// keeps nothing; it may be wanted again.
    pub(super) fn single_answered(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        result: &Result<Reply, BackendError>,
    ) {
        let Ok(Reply::Messaging(MessagingReply::History(page))) = result else {
            return;
        };
        let Some(found) = page.messages.iter().find(|m| m.id == message) else {
            return;
        };
        self.authors.extend(found.people());
        self.quoted.insert(message, found.clone());
        self.keep_context(page);
        // The channel's readers (a thread's root) look again.
        self.changed.entry(channel).or_default();
    }
}
