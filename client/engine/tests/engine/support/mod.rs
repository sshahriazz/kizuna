//! What every engine test shares: a scripted backend ([`Script`]) that
//! records what the engine sends and hands it the events a test queues,
//! the fake clock (moments made up: [`at`]), and the host a test plays on
//! it ([`Host`]: polls after each intent and at each wake). The simulated
//! server with events slipped in is [`Wire`].

pub mod commands;
mod host;
mod wire;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

pub use std::time::Duration;

pub use kizuna_client_core::backend::{
    Backend, ChannelHead, ChannelId, ChatMessage, Command, CommandId, Event, Id, IdempotencyKey,
    Lifecycle, MessageKind, Moment, PersonId, ServerInfo, SessionStart, Status,
};
use kizuna_client_core::sign_in::Principal;
pub use kizuna_client_core::vault::StoredSession;
pub use kizuna_client_engine::{Engine, Mode, Update};

pub use host::Host;
pub use wire::Wire;

/// What the scripted backend saw and will say.
#[derive(Debug)]
pub struct Seen {
    /// The last command id given (ids are 1, 2, …).
    last_id: CommandId,
    /// Commands sent since [`Script::take_sent`], in order, with their ids.
    sent: Vec<(CommandId, Command)>,
    /// What the next poll returns.
    events: VecDeque<Event>,
    status: Status,
    wake: Option<Moment>,
    /// `retry_now` calls.
    pub retries: usize,
    /// The last `set_session` (`None`: never called).
    pub session: Option<Option<String>>,
    /// `lifecycle` calls, in order.
    pub lifecycle: Vec<Lifecycle>,
    /// This run's key prefix: each command's key is it and the id.
    prefix: [u8; 8],
    /// The key each command went with (O4).
    keys: BTreeMap<CommandId, IdempotencyKey>,
}

/// A backend that only does what the test says (shared with the test).
#[derive(Clone)]
pub struct Script(pub Rc<RefCell<Seen>>);

impl Script {
    pub fn new(status: Status) -> Self {
        Self(Rc::new(RefCell::new(Seen {
            last_id: 0,
            sent: Vec::new(),
            events: VecDeque::new(),
            status,
            wake: None,
            retries: 0,
            session: None,
            lifecycle: Vec::new(),
            prefix: [0; 8],
            keys: BTreeMap::new(),
        })))
    }

    /// A backend for another run of the app: its keys start `prefix`.
    pub fn run(status: Status, prefix: u8) -> Self {
        let script = Self::new(status);
        script.0.borrow_mut().prefix = [prefix; 8];
        script
    }

    /// The key command `id` went with.
    pub fn key_of(&self, id: CommandId) -> Option<IdempotencyKey> {
        self.0.borrow().keys.get(&id).copied()
    }

    /// The next poll returns `event` (after those queued before it).
    pub fn say(&self, event: Event) {
        self.0.borrow_mut().events.push_back(event);
    }

    /// The commands sent since last asked.
    pub fn take_sent(&self) -> Vec<(CommandId, Command)> {
        std::mem::take(&mut self.0.borrow_mut().sent)
    }

    pub fn set_wake(&self, wake: Option<Moment>) {
        self.0.borrow_mut().wake = wake;
    }
}

impl Backend for Script {
    fn send(&mut self, command: Command, _now: Moment) -> CommandId {
        let mut seen = self.0.borrow_mut();
        seen.last_id += 1;
        let id = seen.last_id;
        let mut key = [0; 16];
        key[..8].copy_from_slice(&seen.prefix);
        key[8..].copy_from_slice(&id.to_be_bytes());
        seen.keys.insert(id, IdempotencyKey(key));
        seen.sent.push((id, command));
        id
    }

    fn key(&self, id: CommandId) -> Option<IdempotencyKey> {
        self.key_of(id)
    }

    fn send_keyed(&mut self, command: Command, key: IdempotencyKey, now: Moment) -> CommandId {
        let id = self.send(command, now);
        self.0.borrow_mut().keys.insert(id, key);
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

    fn lifecycle(&mut self, change: Lifecycle, _now: Moment) {
        self.0.borrow_mut().lifecycle.push(change);
    }
}

/// A test's id named `name`: its letters as the id's bytes (zeros after),
/// so ids read as names and different names differ (at most 16 bytes).
pub fn id<T>(name: &str) -> Id<T> {
    assert!(name.len() <= 16, "a test id's name is at most 16 bytes");
    let mut bytes = [0; 16];
    for (byte, letter) in bytes.iter_mut().zip(name.bytes()) {
        *byte = letter;
    }
    Id::from_bytes(bytes)
}

pub fn ch(name: &str) -> ChannelId {
    id(name)
}

/// `ms` milliseconds on the fake clock.
pub fn at(ms: u64) -> Moment {
    Moment::from_millis(ms)
}

pub fn connected() -> Status {
    Status::Connected {
        rtt: Duration::from_millis(12),
    }
}

/// Ada's id.
pub fn ada() -> PersonId {
    id("ada")
}

/// Ada, signed in.
pub fn account() -> StoredSession {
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
pub fn engine_in(status: Status, mode: Mode) -> (Engine, Script) {
    let script = Script::new(status);
    let mut engine = Engine::new(Box::new(script.clone()), mode);
    engine.poll(Moment::ZERO);
    (engine, script)
}

/// Live, signed in as Ada, connected.
pub fn signed_in() -> (Engine, Script) {
    engine_in(
        connected(),
        Mode::Live {
            account: Some(account()),
        },
    )
}

/// Live, nobody signed in, connected.
pub fn signed_out() -> (Engine, Script) {
    engine_in(connected(), Mode::Live { account: None })
}

/// What the server says when a connection opens (signed in or not).
pub fn welcome(signed_in: bool) -> ServerInfo {
    ServerInfo {
        server_version: "1.0.0".into(),
        protocol: 1,
        min_client_version: "0.1.0".into(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "s1".into(),
        principal_id: signed_in.then(ada),
        start: SessionStart::New,
        presence_kept: false,
    }
}

/// Message `seq` in `channel`, by `author`.
pub fn message(channel: &str, seq: u64, author: PersonId) -> ChatMessage {
    ChatMessage::new(
        ch(channel),
        id(&format!("{channel}-{seq}")),
        seq,
        author,
        MessageKind::Text(format!("message {seq}").into()),
        1,
    )
}

/// `channel`'s head at `seq`.
pub fn head(channel: &str, seq: u64) -> ChannelHead {
    ChannelHead {
        workspace_id: Some(id("team")),
        channel_id: ch(channel),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: Some(id(&format!("{channel}-{seq}"))),
        last_message_at_ms: 1,
        pin_count: 0,
    }
}

/// Polls at `now`; nothing must be left over from what came before
/// (a test calls it to start from a quiet engine).
pub fn quiet(engine: &mut Engine, now: Moment) {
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

/// The preferences' fetch answered: the synced set, `preferences` with the
/// layout never changed.
pub fn synced(
    preferences: kizuna_client_core::backend::Preferences,
) -> Result<kizuna_client_core::backend::Reply, kizuna_client_core::backend::BackendError> {
    use kizuna_client_core::backend::{IdentityReply, LayoutState, Reply};
    Ok(Reply::Identity(IdentityReply::Synced {
        preferences,
        layout: LayoutState::default(),
    }))
}
