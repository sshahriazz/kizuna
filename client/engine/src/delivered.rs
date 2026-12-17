//! Your sends known by their own messages (O7; docs/02 §9.1): the server
//! puts a send's idempotency key on the copies of its message it gives
//! whoever sent it (pushed, and in pages and resyncs, while it keeps the
//! key), so a send lands when its message comes, before its answer or
//! with every answer lost: shown once, never "Not sent". A send is known
//! by the key it went with alone ([`Backend::key`], or the one it was
//! kept with across quitting, O4), never by its author and words; and
//! only by a message the store took (shown), so its row never goes
//! before its message shows. Landed, its command is settled as if
//! answered: it never goes again nor holds its channel's later sends
//! back, and its answer, if one is on its way, is dropped.
//!
//! [`Backend::key`]: kizuna_client_core::backend::Backend::key

use kizuna_client_core::backend::{
    BackendError, ChatMessage, CommandId, IdempotencyKey, MessageId, MessagingReply, Push, Reply,
};
use kizuna_client_store::LocalId;

use crate::{Engine, Topic};

impl Engine {
    /// A push, after the stores took it: your own new message lands its
    /// send.
    pub(crate) fn own_pushed(&mut self, push: &Push) {
        if let Push::MessagePosted(m, _) = push {
            self.own_arrived(std::iter::once(&**m));
        }
    }

    /// An answer, after the stores took it: a page or a resync with your
    /// own messages in it lands their sends.
    pub(crate) fn own_answered(&mut self, result: &Result<Reply, BackendError>) {
        match result {
            Ok(Reply::Messaging(MessagingReply::History(page))) => {
                self.own_arrived(page.messages.iter());
            }
            Ok(Reply::Messaging(MessagingReply::Deltas(deltas))) => {
                self.own_arrived(
                    deltas
                        .channels
                        .iter()
                        .flat_map(|d| d.messages.iter().chain(&d.updated)),
                );
            }
            _ => {}
        }
    }

    /// The sends in the outbox whose messages are among `arrived` and
    /// shown, by the keys they went with: delivered, their commands
    /// settled.
    fn own_arrived<'m>(&mut self, arrived: impl Iterator<Item = &'m ChatMessage>) {
        let keyed: Vec<(IdempotencyKey, MessageId)> = arrived
            .filter_map(|m| m.send_key.map(|key| (key, m)))
            .filter(|(_, m)| self.messages.get(m.channel_id).iter().any(|s| s.id == m.id))
            .map(|(key, m)| (key, m.id))
            .collect();
        if keyed.is_empty() {
            return;
        }
        let landed: Vec<(LocalId, Option<CommandId>, MessageId)> = self
            .messages
            .all_outgoing()
            .iter()
            .filter_map(|o| {
                let key = o
                    .command_id()
                    .and_then(|id| self.backend.key(id))
                    .or_else(|| self.kept_key(o.local_id))?;
                keyed
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, id)| (o.local_id, o.command_id(), *id))
            })
            .collect();
        for (local, command, id) in landed {
            if self.messages.delivered(local, id)
                && let Some(command) = command
            {
                self.settle_landed(command);
            }
        }
    }

    /// Your send `command` landed by its own message: settled as if
    /// answered (the policy's book, and no longer unanswered).
    fn settle_landed(&mut self, command: CommandId) {
        self.retrying.landed(command);
        let pending = self.pending.remove(&command);
        if self.queued.remove(&command) || pending {
            self.topics.mark(Topic::Outbox);
        }
    }
}
