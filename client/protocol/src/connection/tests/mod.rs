//! The connection against a scripted server on a fake clock: each test
//! plays the host (opening sockets, passing bytes in) and the server's
//! part, and reads what the connection asks for.

use std::time::Duration;

use kizuna_client_core::backend::{Command, Event, Status};
use kizuna_client_core::time::Moment;
use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Command as WireCommand, Control, Reply as WireReply, Welcome, decode, encode, frame,
};

use super::{Closed, Connection, Entropy, Output, PING_BIT, Socket};
use crate::wire::ClientInfo;

mod bounds;
mod control_frames;
mod lifecycle;
mod opening;
mod outbox;
mod resume;
mod session;

/// The heartbeat most tests run with.
const HB: u32 = 100;

const KEY_PREFIX: [u8; 8] = [7, 6, 5, 4, 3, 2, 1, 0];

fn client() -> ClientInfo {
    ClientInfo {
        client_version: "1.2.3".to_owned(),
        platform: "macos".to_owned(),
        channel: "dev".to_owned(),
    }
}

const fn at(ms: u64) -> Moment {
    Moment::from_millis(ms)
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A host and a server around one [`Connection`], on a fake clock.
struct Rig {
    conn: Connection,
    now: Moment,
    /// The last socket the connection asked for.
    socket: Socket,
}

impl Rig {
    /// Started at 0, signed out, jitter seeded with 1.
    fn new() -> Self {
        Self::with(None, 1)
    }

    fn with(token: Option<&str>, seed: u64) -> Self {
        let entropy = Entropy {
            key_prefix: KEY_PREFIX,
            jitter_seed: seed,
        };
        let conn = Connection::new(client(), token.map(str::to_owned), entropy, at(0));
        let mut rig = Self {
            conn,
            now: at(0),
            socket: Socket(0),
        };
        let first = rig.take();
        assert_eq!(first, [Output::Open(rig.socket)], "it opens first");
        rig
    }

    /// Everything the connection asked for, oldest first; notes the
    /// socket of any `Open`.
    fn take(&mut self) -> Vec<Output> {
        let outputs: Vec<_> = std::iter::from_fn(|| self.conn.poll_output()).collect();
        if let Some(socket) = outputs.iter().rev().find_map(|o| match o {
            Output::Open(s) => Some(*s),
            _ => None,
        }) {
            self.socket = socket;
        }
        outputs
    }

    /// The clock reads `ms`; no tick.
    const fn set(&mut self, ms: u64) {
        self.now = at(ms);
    }

    /// The clock reads `ms`, and the connection is woken.
    fn at(&mut self, ms: u64) -> Vec<Output> {
        self.set(ms);
        self.conn.tick(self.now);
        self.take()
    }

    /// Woken at its own next wake.
    fn wake(&mut self) -> Vec<Output> {
        let when = self.conn.next_wake().expect("something is timed");
        self.at(when.as_millis())
    }

    /// The socket is up: what it wrote (the `Hello`).
    fn up(&mut self) -> Vec<Output> {
        self.conn.opened(self.socket, self.now);
        self.take()
    }

    /// The server says `body`.
    fn say(&mut self, body: Body) -> Vec<Output> {
        self.raw(&encode(&frame(body)))
    }

    /// The server sends `bytes`.
    fn raw(&mut self, bytes: &[u8]) -> Vec<Output> {
        self.conn.received(self.socket, bytes, self.now);
        self.take()
    }

    /// The socket is up and the server welcomes it (heartbeat [`HB`]).
    fn admit(&mut self) -> Vec<Output> {
        let hello = written(&self.up());
        assert!(matches!(hello.as_slice(), [Body::Hello(_)]), "{hello:?}");
        self.say(welcome(HB))
    }

    /// The socket breaks.
    fn lose(&mut self) -> Vec<Output> {
        self.conn.closed(self.socket, Closed::Lost, self.now);
        self.take()
    }

    fn send(&mut self, id: u64, command: Command) -> Vec<Output> {
        self.conn.send(id, command);
        self.take()
    }
}

fn welcome(heartbeat_ms: u32) -> Body {
    Body::Welcome(Welcome {
        server_version: "0.9.0".to_owned(),
        min_client_version: "0.1.0".to_owned(),
        heartbeat_interval_ms: heartbeat_ms,
        session_id: vec![0xab, 0x01],
        ..Welcome::default()
    })
}

fn ok(req_id: u64) -> Body {
    Body::Reply(WireReply {
        req_id,
        result: Some(reply::Result::Ok(Any::default())),
    })
}

fn control(action: control::Action) -> Body {
    Body::Control(Control {
        action: Some(action),
    })
}

/// The app's events among `outputs`.
fn events(outputs: &[Output]) -> Vec<Event> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Event(e) => Some(Event::clone(e)),
            _ => None,
        })
        .collect()
}

/// The frames written among `outputs`, decoded.
fn written(outputs: &[Output]) -> Vec<Body> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Write(_, bytes) => decode(bytes).ok().and_then(|f| f.body),
            _ => None,
        })
        .collect()
}

/// The app's commands written among `outputs` (heartbeats and the
/// connection's own pings left out).
fn commands(outputs: &[Output]) -> Vec<WireCommand> {
    written(outputs)
        .into_iter()
        .filter_map(|b| match b {
            Body::Command(c) if c.req_id & PING_BIT == 0 => Some(c),
            _ => None,
        })
        .collect()
}

/// The ids of the app's commands written among `outputs`, in order.
fn ids(outputs: &[Output]) -> Vec<u64> {
    commands(outputs).iter().map(|c| c.req_id).collect()
}

/// The idempotency key command `id` goes with.
fn key(id: u64) -> Vec<u8> {
    let mut key = KEY_PREFIX.to_vec();
    key.extend_from_slice(&id.to_be_bytes());
    key
}

/// The wait a `Reconnecting` among `outputs` announces: (attempt, when).
fn reconnecting(outputs: &[Output]) -> (u32, Moment) {
    events(outputs)
        .into_iter()
        .find_map(|e| match e {
            Event::Status(Status::Reconnecting { attempt, retry_at }) => Some((attempt, retry_at)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("reconnecting, saw {outputs:?}"))
}
