//! Your changes to messages (C22): an edit, a delete, a reaction or a pin,
//! applied when answered (the push that follows changes nothing more), its
//! seq accounted for; and slow mode, from your sends' answers.

use std::time::Duration;

use kizuna_client_core::backend::{
    BackendError, Body, ChannelId, CommandId, MessageId, MessageKind, MessagingReply, Moment, Reply,
};

use super::Messages;

/// A change to a message of yours (or to one you manage) asked of the
/// server ([`Messages::asked_change`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageChange {
    /// New words (checked by the body rule, or the formatting rules: then
    /// formatted, F-C31), as they show once answered.
    Edit(Body),
    Delete,
    /// Add (`add`) or take back your `emoji`.
    React {
        emoji: String,
        add: bool,
    },
    /// Pin, or unpin.
    Pin(bool),
}

/// A change on its way: to which message, and what.
#[derive(Debug, Clone)]
pub(super) struct Change {
    channel: ChannelId,
    message: MessageId,
    what: MessageChange,
}

impl Messages {
    /// Command `id` asks for `what` on message `message` of `channel`; its
    /// answer is applied when it comes (a refusal changes nothing).
    pub fn asked_change(
        &mut self,
        id: CommandId,
        channel: ChannelId,
        message: MessageId,
        what: MessageChange,
    ) {
        self.changes.insert(
            id,
            Change {
                channel,
                message,
                what,
            },
        );
    }

    /// A change of yours answered: applied if it changed something, and
    /// its seq accounted for.
    pub(super) fn change_answered(
        &mut self,
        change: &Change,
        result: &Result<Reply, BackendError>,
    ) {
        let Ok(Reply::Messaging(reply)) = result else {
            return;
        };
        let (channel, message) = (change.channel, change.message);
        let seq = match (reply, &change.what) {
            (
                MessagingReply::Edited {
                    changed: true,
                    seq,
                    edited_at_ms,
                },
                MessageChange::Edit(body),
            ) => {
                self.amend(channel, message, |m| {
                    m.kind = MessageKind::Text(body.clone());
                    m.edited_at_ms = Some(*edited_at_ms);
                });
                *seq
            }
            (MessagingReply::Deleted { changed: true, seq }, MessageChange::Delete) => {
                self.deleted(channel, message);
                *seq
            }
            (
                MessagingReply::Reacted {
                    changed: true,
                    seq,
                    count,
                },
                MessageChange::React { emoji, add },
            ) => {
                self.amend(channel, message, |m| {
                    m.set_reaction(emoji, *count, Some(*add));
                });
                *seq
            }
            (
                MessagingReply::Pinned {
                    changed: true,
                    seq,
                    pin_count,
                },
                MessageChange::Pin(pin),
            ) => {
                self.amend(channel, message, |m| m.pinned = *pin);
                self.pin_count_now(channel, *pin_count);
                *seq
            }
            // Nothing changed (it was so already), or not the answer asked
            // for.
            _ => return,
        };
        self.covered(channel, seq);
    }

    /// Slow mode (10.4), from the answer to command `id` (at `now`) if it
    /// carried a message of yours: sent, the channel takes the next one
    /// when the server says; refused as too soon, after its wait.
    /// Called before [`Messages::replied`], which lets the message go.
    pub fn slow_mode(&mut self, id: CommandId, result: &Result<Reply, BackendError>, now: Moment) {
        let Some(channel) = self
            .outbox
            .iter()
            .find(|o| o.command == Some(id))
            .map(|o| o.channel)
        else {
            return;
        };
        self.slow_mode_in(channel, result, now);
    }

    /// Slow mode in `channel` from the answer to one of your sends to it,
    /// as [`Messages::slow_mode`]: for a send that landed by its own
    /// message before its answer came (O7), so the outbox no longer holds
    /// it, the answer still starts the countdown.
    pub fn slow_mode_in(
        &mut self,
        channel: ChannelId,
        result: &Result<Reply, BackendError>,
        now: Moment,
    ) {
        let wait = match result {
            Ok(Reply::Messaging(MessagingReply::MessageSent {
                next_post_at_ms,
                created_at_ms,
                ..
            })) => next_post_at_ms
                .map(|at| Duration::from_millis(u64::try_from(at - created_at_ms).unwrap_or(0))),
            Err(e @ BackendError::Api(api)) if e.is_slowed() => api.retry_after,
            _ => return,
        };
        let until = wait.map(|wait| now + wait);
        let before = match until {
            Some(until) => self.slow_until.insert(channel, until),
            None => self.slow_until.remove(&channel),
        };
        if before != until {
            self.changed.entry(channel).or_default();
        }
    }

    /// When `channel`'s slow mode lets your next message go (`None`: it
    /// does now, or `now` passed it since [`Messages::slow_modes_end`]).
    #[must_use]
    pub fn slow_mode_ends(&self, channel: ChannelId) -> Option<Moment> {
        self.slow_until.get(&channel).copied()
    }

    /// Forgets the slow modes over by `now` (their window changes: the
    /// countdown goes).
    pub fn slow_modes_end(&mut self, now: Moment) {
        let changed = &mut self.changed;
        self.slow_until.retain(|channel, until| {
            let on = *until > now;
            if !on {
                changed.entry(*channel).or_default();
            }
            on
        });
    }
}
