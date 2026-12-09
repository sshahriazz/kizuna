//! The engine's tests: plain Rust, a fake clock (moments made up), no
//! window (C15 brings `kizuna-session`'s GPUI tests here too). A scripted backend ([`Script`]) records what the engine sends
//! and hands it the events a test queues, so each test sees exactly what
//! an intent or an event marks. `mock` runs the simulation end to end.
//!
//! The rule under test (C2.1): each intent and each event marks exactly
//! the topics whose state it changed, and no others; revisions only grow.

mod account;
mod events;
mod intents;
mod mock;
mod revisions;
mod sending;
mod settings;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use kizuna_client_core::backend::{
    Backend, ChannelHead, ChannelId, ChatMessage, Command, CommandId, Event, Id, MessageKind,
    Moment, PersonId, ServerInfo, Status,
};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::StoredSession;

use crate::{Engine, Mode, Update};

/// What the scripted backend saw and will say.
#[derive(Debug)]
struct Seen {
    /// The last command id given (ids are 1, 2, …).
    last_id: CommandId,
    /// Commands sent since [`Script::take_sent`], in order, with their ids.
    sent: Vec<(CommandId, Command)>,
    /// What the next poll returns.
    events: VecDeque<Event>,
    status: Status,
    wake: Option<Moment>,
    /// `retry_now` calls.
    retries: usize,
    /// The last `set_session` (`None`: never called).
    session: Option<Option<String>>,
}

/// A backend that only does what the test says (shared with the test).
#[derive(Clone)]
struct Script(Rc<RefCell<Seen>>);

impl Script {
    fn new(status: Status) -> Self {
        Self(Rc::new(RefCell::new(Seen {
            last_id: 0,
            sent: Vec::new(),
            events: VecDeque::new(),
            status,
            wake: None,
            retries: 0,
            session: None,
        })))
    }

    /// The next poll returns `event` (after those queued before it).
    fn say(&self, event: Event) {
        self.0.borrow_mut().events.push_back(event);
    }

    /// The commands sent since last asked.
    fn take_sent(&self) -> Vec<(CommandId, Command)> {
        std::mem::take(&mut self.0.borrow_mut().sent)
    }

    fn set_wake(&self, wake: Option<Moment>) {
        self.0.borrow_mut().wake = wake;
    }
}

impl Backend for Script {
    fn send(&mut self, command: Command, _now: Moment) -> CommandId {
        let mut seen = self.0.borrow_mut();
        seen.last_id += 1;
        let id = seen.last_id;
        seen.sent.push((id, command));
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, _now: Moment) {
        self.0.borrow_mut().sent.push((id, command));
    }

    fn poll(&mut self, _now: Moment) -> Vec<Event> {
        self.0.borrow_mut().events.drain(..).collect()
    }

    fn next_wake(&self) -> Option<Moment> {
        self.0.borrow().wake
    }

    fn status(&self) -> Status {
        self.0.borrow().status
    }

    fn retry_now(&mut self, _now: Moment) {
        self.0.borrow_mut().retries += 1;
    }

    fn set_session(&mut self, token: Option<String>) {
        self.0.borrow_mut().session = Some(token);
    }
}

/// A test's id named `name`: its letters as the id's bytes (zeros after),
/// so ids read as names and different names differ (at most 16 bytes).
fn id<T>(name: &str) -> Id<T> {
    assert!(name.len() <= 16, "a test id's name is at most 16 bytes");
    let mut bytes = [0; 16];
    for (byte, letter) in bytes.iter_mut().zip(name.bytes()) {
        *byte = letter;
    }
    Id::from_bytes(bytes)
}

fn ch(name: &str) -> ChannelId {
    id(name)
}

/// `ms` milliseconds on the fake clock.
fn at(ms: u64) -> Moment {
    Moment::from_millis(ms)
}

fn connected() -> Status {
    Status::Connected {
        rtt: Duration::from_millis(12),
    }
}

/// Ada's id.
fn ada() -> PersonId {
    id("ada")
}

/// Ada, signed in.
fn account() -> StoredSession {
    StoredSession {
        token: "secret".into(),
        session_id: "session".into(),
        device_id: "device".into(),
        principal: Principal {
            id: ada().to_string(),
            username: "ada".into(),
            display_name: "Ada".into(),
            username_confirmed: true,
        },
    }
}

/// An engine on a scripted backend in `status` and `mode`, with what its
/// start left to poll (a bad id's warning, say) already polled.
fn engine_in(status: Status, mode: Mode) -> (Engine, Script) {
    let script = Script::new(status);
    let mut engine = Engine::new(Box::new(script.clone()), mode);
    engine.poll(Moment::ZERO);
    (engine, script)
}

/// Live, signed in as Ada, connected.
fn signed_in() -> (Engine, Script) {
    engine_in(
        connected(),
        Mode::Live {
            account: Some(account()),
        },
    )
}

/// Live, nobody signed in, connected.
fn signed_out() -> (Engine, Script) {
    engine_in(connected(), Mode::Live { account: None })
}

/// What the server says when a connection opens (signed in or not).
fn welcome(signed_in: bool) -> ServerInfo {
    ServerInfo {
        server_version: "1.0.0".into(),
        protocol: 1,
        min_client_version: "0.1.0".into(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "s1".into(),
        principal_id: signed_in.then(ada),
    }
}

/// Message `seq` in `channel`, by `author`.
fn message(channel: &str, seq: u64, author: PersonId) -> ChatMessage {
    ChatMessage {
        channel_id: ch(channel),
        id: id(&format!("{channel}-{seq}")),
        seq,
        author_id: author,
        kind: MessageKind::Text(format!("message {seq}")),
        created_at_ms: 1,
    }
}

/// `channel`'s head at `seq`.
fn head(channel: &str, seq: u64) -> ChannelHead {
    ChannelHead {
        workspace_id: Some(id("team")),
        channel_id: ch(channel),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: Some(id(&format!("{channel}-{seq}"))),
        last_message_at_ms: 1,
    }
}

/// Polls at `now`; nothing must be left over from what came before
/// (a test calls it to start from a quiet engine).
fn quiet(engine: &mut Engine, now: Moment) {
    let update = engine.poll(now);
    assert_eq!(
        update,
        Update {
            next_wake: update.next_wake,
            ..Update::default()
        },
        "not quiet"
    );
}
