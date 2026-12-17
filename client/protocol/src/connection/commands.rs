//! The app's commands: written now on an open connection, else waiting in
//! the outbox; at most [`MAX_UNANSWERED`](super::MAX_UNANSWERED) of them
//! unanswered, and one more refused at once (C11).

use kizuna_client_core::backend::{Command, CommandId, Event, IdempotencyKey, Refusal};
use kizuna_contract_envelope::Frame;

use super::{Connection, Phase};
use crate::wire;

impl Connection {
    /// Sends command `id`: now when connected, else it waits in the outbox
    /// ([`Event::Queued`]). One already waiting or on its way is left to
    /// its first answer. Refused at once ([`Refusal::NotConnected`]) after
    /// [`Connection::stop`], or when
    /// [`MAX_UNANSWERED`](super::MAX_UNANSWERED) commands are unanswered
    /// already.
    pub fn send(&mut self, id: CommandId, command: Command) {
        let full = self.outbox.len() + self.in_flight.len() >= self.max_unanswered;
        match &self.phase {
            Phase::Done => self.refuse(id),
            _ if self.waiting(id) => {}
            _ if full => self.refuse(id),
            Phase::Open(session) => {
                let socket = session.socket();
                let frame = self.command_frame(id, &command);
                self.in_flight.insert(id, command);
                self.write(socket, &frame);
            }
            Phase::Opening { .. } | Phase::Waiting { .. } | Phase::Stopped | Phase::Suspended => {
                self.outbox.insert(id, command);
                self.emit(Event::Queued(id));
            }
        }
    }

    /// Retry (slice 6.3): command `id` again, under its own id, so with
    /// its own idempotency key, as [`Connection::send`] does. That the id
    /// was ever sent is the caller's to check (it numbers the commands).
    pub fn resend(&mut self, id: CommandId, command: Command) {
        self.send(id, command);
    }

    /// Command `id` under `key`, the key an earlier run of the app sent it
    /// with (O4): as [`Connection::send`] otherwise, and
    /// [`Connection::resend`] of `id` keeps `key`.
    pub fn send_keyed(&mut self, id: CommandId, key: IdempotencyKey, command: Command) {
        self.keep_key(id, key);
        self.send(id, command);
    }

    /// Command `id` goes under `key` whenever it goes (O4): a new
    /// connection told what one before it sent under an earlier run's key
    /// (the live backend's restart after a panic, O6).
    pub fn keep_key(&mut self, id: CommandId, key: IdempotencyKey) {
        self.keys.insert(id, key);
    }

    /// Command `id` on the wire, with its idempotency key.
    pub(super) fn command_frame(&self, id: CommandId, command: &Command) -> Frame {
        let key = match self.keys.get(&id) {
            Some(kept) => *kept,
            None => idempotency_key(self.key_prefix, id),
        };
        wire::command_frame(id, Some(key.0.to_vec()), command)
    }

    /// Lifts or lowers [`MAX_UNANSWERED`](super::MAX_UNANSWERED) (tests).
    #[cfg(test)]
    pub(super) fn set_max_unanswered(&mut self, max: usize) {
        self.max_unanswered = max;
    }

    /// Waits for the connection: a command already waiting or on its way
    /// (sent again under its id) is left to its first answer. Two lookups,
    /// so a send costs the same however full the outbox is.
    fn waiting(&self, id: CommandId) -> bool {
        self.in_flight.contains_key(&id) || self.outbox.contains_key(&id)
    }

    /// Command `id` didn't go, and won't: nothing was sent.
    fn refuse(&mut self, id: CommandId) {
        self.emit(Event::Reply(id, Err(Refusal::NotConnected.into())));
    }

    /// The person changed (F-C17): every command waiting or on its way
    /// was typed as the one before, so each is answered with a refusal,
    /// in id order, and none goes as the new one. One on its way may
    /// already have run (its answer is lost with the connection), so
    /// `NotConnected` isn't strictly "nothing went"; nobody retries it:
    /// the person's stores and screens went with the token change.
    pub(super) fn refuse_unanswered(&mut self) {
        let mut ids: Vec<CommandId> = std::mem::take(&mut self.in_flight).into_keys().collect();
        ids.extend(std::mem::take(&mut self.outbox).into_keys());
        ids.sort_unstable();
        for id in ids {
            self.refuse(id);
        }
        self.keys.clear();
    }
}

/// The idempotency key command `id` goes with in a run whose random
/// prefix is `prefix`: the prefix, then the id (big-endian).
#[must_use]
pub fn idempotency_key(prefix: [u8; 8], id: CommandId) -> IdempotencyKey {
    let mut key = [0; 16];
    let (head, tail) = key.split_at_mut(8);
    head.copy_from_slice(&prefix);
    tail.copy_from_slice(&id.to_be_bytes());
    IdempotencyKey(key)
}
