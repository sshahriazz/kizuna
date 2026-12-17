//! The simulated server (`MockBackend`) as a live one, with a tap on the
//! wire: events a test slips in (a `Welcome`, a sign-out, a push), the
//! commands it was sent, answers lost on the way back, and what happens
//! on the server meanwhile (someone else's doing, through its hooks).

use std::cell::RefCell;
use std::rc::Rc;

use kizuna_client_core::backend::{
    ApiError, Backend, BackendError, Command, CommandId, ErrorCode, Event, IdempotencyKey,
    Lifecycle, MessagingReply, MockBackend, Moment, Push, Reply, Simulation, Status,
};
use kizuna_client_core::vault::StoredSession;
use kizuna_client_engine::Mode;

use super::Host;

/// What went over the wire, and what the test slips in.
#[derive(Default)]
struct Tap {
    /// Arrive at the next poll, before the mock's own events.
    inject: Vec<Event>,
    /// Every command sent, a resend's too, in order, with its id.
    sent: Vec<(CommandId, Command)>,
    /// Sends whose answers (and pushes) are lost on the way back, as if
    /// the connection dropped after the server committed them: once per
    /// entry (an id twice: its first two answers).
    lost: Vec<CommandId>,
    /// Commands sent again (Retry), by id.
    resent: Vec<CommandId>,
    /// Done to the server before the next poll (O1: someone posts while
    /// the connection is down).
    meanwhile: Vec<Act>,
    /// Every event handed to the engine, in order (O1: what arrived
    /// once, counted where it enters, not after a store's dedupe).
    heard: Vec<Event>,
}

/// Something done to the server (its hooks stand in for other people).
type Act = Box<dyn FnOnce(&mut MockBackend)>;

/// The test's end of the wire (shared with the backend).
#[derive(Clone, Default)]
pub struct Wire(Rc<RefCell<Tap>>);

impl Wire {
    /// The mock, live, signed in as `account` (`None`: nobody), and the
    /// wire to it.
    pub fn live(mock: MockBackend, account: Option<StoredSession>) -> (Host, Self) {
        let wire = Self::default();
        let backend = Tapped {
            mock,
            tap: wire.clone(),
        };
        let host = Host::start(Box::new(backend), Mode::Live { account });
        (host, wire)
    }

    /// The next poll brings `events` (before the mock's own).
    pub fn inject(&self, events: impl IntoIterator<Item = Event>) {
        self.0.borrow_mut().inject.extend(events);
    }

    /// Every command sent so far, in order.
    pub fn sent(&self) -> Vec<Command> {
        self.0
            .borrow()
            .sent
            .iter()
            .map(|(_, c)| c.clone())
            .collect()
    }

    /// The last command's id.
    pub fn last_id(&self) -> Option<CommandId> {
        self.0.borrow().sent.last().map(|(id, _)| *id)
    }

    /// Command `id`'s next `times` answers (and their pushes) will be lost:
    /// each answered `UNAVAILABLE`, which the retry policy sends again.
    pub fn lose(&self, id: CommandId, times: usize) {
        self.0
            .borrow_mut()
            .lost
            .extend(std::iter::repeat_n(id, times));
    }

    /// The commands sent again, by id.
    pub fn resent(&self) -> Vec<CommandId> {
        self.0.borrow().resent.clone()
    }

    /// Every event handed to the engine so far, in order.
    pub fn heard(&self) -> Vec<Event> {
        self.0.borrow().heard.clone()
    }

    /// `act` happens on the server before the next poll (its hooks stand
    /// in for other people).
    pub fn meanwhile(&self, act: impl FnOnce(&mut MockBackend) + 'static) {
        self.0.borrow_mut().meanwhile.push(Box::new(act));
    }
}

/// The mock, tapped.
struct Tapped {
    mock: MockBackend,
    tap: Wire,
}

impl Backend for Tapped {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        let id = self.mock.send(command.clone(), now);
        self.tap.0.borrow_mut().sent.push((id, command));
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        {
            let mut tap = self.tap.0.borrow_mut();
            tap.resent.push(id);
            tap.sent.push((id, command.clone()));
        }
        self.mock.resend(id, command, now);
    }

    fn key(&self, id: CommandId) -> Option<IdempotencyKey> {
        self.mock.key(id)
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let mut tap = self.tap.0.borrow_mut();
        for act in std::mem::take(&mut tap.meanwhile) {
            act(&mut self.mock);
        }
        let mut events = std::mem::take(&mut tap.inject);
        let mut gone = Vec::new();
        for event in self.mock.poll(now) {
            match event {
                Event::Reply(
                    id,
                    Ok(Reply::Messaging(MessagingReply::MessageSent { id: message, .. })),
                ) if tap.lost.contains(&id) => {
                    if let Some(at) = tap.lost.iter().position(|l| *l == id) {
                        tap.lost.remove(at);
                    }
                    gone.push(message);
                    events.push(Event::Reply(
                        id,
                        Err(BackendError::Api(ApiError::new(
                            ErrorCode::Unavailable,
                            "The connection dropped before the answer came.",
                        ))),
                    ));
                }
                Event::Pushed(Push::MessagePosted(m, _)) if gone.contains(&m.id) => {}
                other => events.push(other),
            }
        }
        tap.heard.extend(events.iter().cloned());
        events
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.mock.status()
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        self.mock.simulate(simulation, now)
    }

    fn retry_now(&mut self, now: Moment) {
        self.mock.retry_now(now);
    }

    fn lifecycle(&mut self, change: Lifecycle, now: Moment) {
        self.mock.lifecycle(change, now);
    }
}
