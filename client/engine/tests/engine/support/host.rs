//! The host a test plays: it drives the engine the way `kizuna-session`
//! does (a poll after each intent, and at each wake the engine hands
//! back), on a fake clock that only moves when the test says
//! ([`Host::wait`]). No window, no sleeping, no real clock.

use std::ops::Deref;

use kizuna_client_core::backend::{Backend, BackendError, ChannelId, CommandId, Moment, Reply};
use kizuna_client_engine::{Effect, Engine, Intent, Mode, Notice, Outcome, Topic, Update};
use kizuna_client_store::MessageKey;

use super::Duration;

/// More wakes than this within one [`Host::wait`]: the engine keeps waking
/// without time passing.
const WAKES_MAX: usize = 10_000;

/// The engine and the fake clock, and what its polls handed back.
pub struct Host {
    engine: Engine,
    now: Moment,
    /// The topics each poll named, in order (a topic once per poll), since
    /// [`Host::forget`].
    pub topics: Vec<Topic>,
    /// The notices, in order, since [`Host::forget`].
    pub notices: Vec<Notice>,
    /// The effects, in order, since [`Host::forget`].
    pub effects: Vec<Effect>,
    /// Everything screen readers heard since the start: (text, urgent).
    said: Vec<(String, bool)>,
}

impl Deref for Host {
    type Target = Engine;

    fn deref(&self) -> &Engine {
        &self.engine
    }
}

impl Host {
    /// The engine on `backend` in `mode`, polled at the clock's origin (as
    /// a host does when it starts).
    pub fn start(backend: Box<dyn Backend>, mode: Mode) -> Self {
        let mut host = Self {
            engine: Engine::new(backend, mode),
            now: Moment::ZERO,
            topics: Vec::new(),
            notices: Vec::new(),
            effects: Vec::new(),
            said: Vec::new(),
        };
        host.poll();
        host
    }

    /// Now, on the fake clock.
    pub fn now(&self) -> Moment {
        self.now
    }

    /// Hands the engine `intent` now and polls (what views do).
    pub fn handle(&mut self, intent: Intent) -> Outcome {
        let outcome = self.engine.handle(intent, self.now);
        self.poll();
        outcome
    }

    /// The command `intent` sent (it must send one).
    pub fn ask(&mut self, intent: Intent) -> CommandId {
        match self.handle(intent) {
            Outcome::Sent(id) => id,
            other => panic!("not sent: {other:?}"),
        }
    }

    /// Polls now (the backend had news), keeping what it hands back.
    pub fn poll(&mut self) {
        let update = self.engine.poll(self.now);
        self.keep(update);
    }

    /// `ms` pass: polls at each wake the engine asks for on the way, as a
    /// host's timer would, and stops at the end of the wait.
    pub fn wait(&mut self, ms: u64) {
        let until = self.now + Duration::from_millis(ms);
        for _ in 0..WAKES_MAX {
            match self.engine.next_wake() {
                Some(wake) if wake <= until => {
                    self.now = self.now.max(wake);
                    self.poll();
                }
                _ => {
                    self.now = until;
                    return;
                }
            }
        }
        panic!("the engine keeps waking before {until:?}");
    }

    /// Listens afresh: forgets the topics, notices and effects heard so
    /// far (not what was said).
    pub fn forget(&mut self) {
        self.topics.clear();
        self.notices.clear();
        self.effects.clear();
    }

    /// What screen readers heard last.
    pub fn said(&self) -> Option<&str> {
        self.said.last().map(|(text, _)| text.as_str())
    }

    /// Everything screen readers heard since the start: (text, urgent).
    pub fn all_said(&self) -> &[(String, bool)] {
        &self.said
    }

    /// How many polls named `topic` since [`Host::forget`].
    pub fn heard(&self, topic: Topic) -> usize {
        self.topics.iter().filter(|t| **t == topic).count()
    }

    /// The server's answer to command `id`, if it came since
    /// [`Host::forget`].
    pub fn replied(&self, id: CommandId) -> Option<&Result<Reply, BackendError>> {
        self.notices.iter().find_map(|n| match n {
            Notice::Replied(got, result) if *got == id => Some(result),
            _ => None,
        })
    }

    /// What arrived live in `channel` since [`Host::forget`], in order.
    pub fn arrived(&self, channel: ChannelId) -> Vec<MessageKey> {
        self.notices
            .iter()
            .filter_map(|n| match n {
                Notice::Arrived { channel: c, added } if *c == channel => Some(added.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn keep(&mut self, update: Update) {
        let Update {
            topics,
            effects,
            notices,
            next_wake: _,
        } = update;
        for effect in &effects {
            if let Effect::Announce { text, urgent, .. } = effect {
                self.said.push((text.clone(), *urgent));
            }
        }
        self.topics.extend(topics);
        self.notices.extend(notices);
        self.effects.extend(effects);
    }
}
