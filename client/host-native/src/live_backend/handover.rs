//! The socket thread's events on their way to the app (C11, plan step
//! C3.4): a bounded queue that the app takes whole at each poll. When the
//! app falls behind and the queue is full, pushes stop going in and the
//! next take ends with [`Event::Resync`]: the engine asks the server again
//! for what it holds, instead of the queue growing.
//!
//! Past [`HANDOVER_LIMIT`] events:
//!
//! - **Pushes are left out** ([`Event::Pushed`]). Each is a change to
//!   something the server can be asked for again, and the resync asks for
//!   all of it, as a new connection does. However many were left out, the
//!   take ends with one resync.
//! - **A round trip takes the place of the one before it:** a `Connected`
//!   right after a `Connected` only carries a newer round trip.
//! - **The heartbeat's heads are dropped** ([`Event::Heads`]): they only
//!   say what may be missing, and the next heartbeat says it again; the
//!   pushes left out bring a resync anyway.
//! - **Typing is dropped** ([`Push::TypingStarted`]), without a resync:
//!   it is live-only (the server never replays it either) and ends on its
//!   own in seconds.
//! - **Everything else still goes in.** Answers ([`Event::Reply`], and
//!   [`Event::Queued`] before one): the engine waits for each, and there
//!   is one per command it sent (the connection holds at most
//!   `MAX_UNANSWERED` unanswered). The connection's own changes (welcome,
//!   the replay's end, reconnecting, update required, signed out): a few
//!   per reconnect, and the engine acts on each one (an announcement, the
//!   outbox going out, held alerts let go, an account forgotten), so none
//!   may be merged away.
//!
//! The server's `Control.Resync` (the connection's [`Event::Resync`]) is
//! the same news as falling behind: it marks the take and is never queued,
//! so the two together still make one resync. Coming last, the resync's
//! fetches are answered with the server's state after every push left out.

use std::collections::VecDeque;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};

use kizuna_client_core::backend::{CommandId, Event, Push, Status};
use tokio::sync::Notify;

use super::{FromConn, HANDOVER_LIMIT};

/// The queue, shared by the socket thread ([`Handover::put`]) and the app
/// ([`Handover::take`]).
#[derive(Default)]
pub(super) struct Handover {
    queue: Mutex<Queue>,
    /// Everyone waiting for answers ([`Handover::answered`]), at each put.
    put: Notify,
}

#[derive(Default)]
struct Queue {
    /// Oldest first.
    events: VecDeque<FromConn>,
    /// The next take ends with a resync: pushes were left out since the
    /// last one, or the server said so.
    resync: bool,
}

impl Handover {
    /// From the socket thread: `from`, unless it is left out (see the
    /// module docs).
    pub(super) fn put(&self, from: FromConn) {
        self.lock().put(from);
        self.put.notify_waiters();
    }

    /// Ends once the answer to each of `ids` is handed over (as the app
    /// quits, no take comes: they wait here).
    pub(super) async fn answered(&self, ids: &[CommandId]) {
        loop {
            // Listening before looking: a put between the two still wakes.
            let mut next = pin!(self.put.notified());
            next.as_mut().enable();
            if ids.iter().all(|id| self.holds_answer(*id)) {
                return;
            }
            next.await;
        }
    }

    /// Whether the answer to command `id` is handed over and not taken
    /// yet (everything the server wrote before it is in by then, or left
    /// out).
    pub(super) fn holds_answer(&self, id: CommandId) -> bool {
        self.lock().events.iter().any(|from| {
            event(from).is_some_and(|e| matches!(e, Event::Reply(answered, _) if *answered == id))
        })
    }

    /// Whether the app has still to hear that its connection changed: it
    /// dropped, another was welcomed, or pushes were left out.
    pub(super) fn holds_a_change(&self) -> bool {
        let queue = self.lock();
        queue.resync || queue.events.iter().any(is_a_change)
    }

    /// For the app: everything handed over since the last take, oldest
    /// first, and whether to resync after it.
    pub(super) fn take(&self) -> (VecDeque<FromConn>, bool) {
        let mut queue = self.lock();
        let events = std::mem::take(&mut queue.events);
        (events, std::mem::take(&mut queue.resync))
    }

    /// Each change under the lock is one whole put or take, so a panic
    /// elsewhere while it was held leaves the queue as it should be.
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Queue {
    fn put(&mut self, from: FromConn) {
        let full = self.events.len() >= HANDOVER_LIMIT;
        if full && (is_heads(&from) || is_typing(&from)) {
            return;
        }
        if is_resync(&from) || (full && is_push(&from)) {
            self.resync = true;
            return;
        }
        if full && is_round_trip(&from) && self.events.back().is_some_and(is_round_trip) {
            self.events.pop_back();
        }
        self.events.push_back(from);
    }
}

/// The event `from` carries, if it is one.
fn event(from: &FromConn) -> Option<&Event> {
    match from {
        FromConn::Event(event) => Some(event),
        FromConn::Reconnecting { .. } | FromConn::SignedOut { .. } => None,
    }
}

fn is_resync(from: &FromConn) -> bool {
    event(from).is_some_and(|e| matches!(e, Event::Resync))
}

fn is_push(from: &FromConn) -> bool {
    event(from).is_some_and(|e| matches!(e, Event::Pushed(_)))
}

fn is_heads(from: &FromConn) -> bool {
    event(from).is_some_and(|e| matches!(e, Event::Heads(_)))
}

/// The connection dropped, or another began.
fn is_a_change(from: &FromConn) -> bool {
    match event(from) {
        Some(Event::Welcome(_)) => true,
        Some(Event::Status(status)) => !status.is_connected(),
        Some(_) => false,
        None => true,
    }
}

/// Someone typing: live-only, over in seconds.
fn is_typing(from: &FromConn) -> bool {
    event(from).is_some_and(|e| matches!(e, Event::Pushed(Push::TypingStarted(_))))
}

/// A round trip measured: connected, as before or newly.
fn is_round_trip(from: &FromConn) -> bool {
    event(from).is_some_and(|e| matches!(e, Event::Status(Status::Connected { .. })))
}

#[cfg(test)]
impl Handover {
    /// The events handed over and not taken yet, as the socket thread put
    /// them (tests: what it made before the app's poll).
    pub(super) fn held(&self) -> Vec<Event> {
        self.lock()
            .events
            .iter()
            .filter_map(event)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests;
