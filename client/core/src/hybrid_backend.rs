//! The live connection with the mock behind it (slice 2.3, owner's
//! decision): until the server has a command, the on-device mock answers
//! it, so no feature goes missing on the way from mock to real.
//!
//! - **The connection is real:** status, round trip, reconnects, update
//!   required, `Welcome` and pushed events come from the [`LiveBackend`];
//!   so does every command the server has (`Ping`; the sessions list and
//!   revoking, slice 3.3; workspaces and invites, 4.1 and 4.2; channels and
//!   categories, 5.1; subscribing, sending messages and profiles, 6.1).
//! - **The rest is the mock's** (`Post`, the sample workspaces' messages,
//!   which never reach a server), but
//!   only while the real connection is up: sent while it isn't, a post is
//!   `Queued` and goes to the mock once it is. The mock's posting limit
//!   (like the server's) still applies, and *Hit the rate limit* still
//!   works; the other Developer → Network faults are the real network's
//!   now, so they don't apply.
//!
//! As the server gains commands, they move from [`HybridBackend::routes`]'
//! mock side to the live side, one family at a time.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::Notify;

use crate::backend::{Backend, Command, CommandId, Event, MockBackend, Simulation, Status};
use crate::live_backend::LiveBackend;

/// Which side answers a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Live,
    Mock,
}

/// The real connection, with the mock answering what the server can't yet.
pub struct HybridBackend {
    live: LiveBackend,
    mock: MockBackend,
    next_id: CommandId,
    /// Each side's command ids, to the app's.
    ids: HashMap<(Side, CommandId), CommandId>,
    /// The mock's commands waiting for the real connection, oldest first.
    held: VecDeque<(CommandId, Command)>,
    events: Vec<Event>,
}

impl HybridBackend {
    #[must_use]
    pub fn new(live: LiveBackend) -> Self {
        Self {
            live,
            mock: MockBackend::connected(),
            next_id: 1,
            ids: HashMap::new(),
            held: VecDeque::new(),
            events: Vec::new(),
        }
    }

    /// Where `command` goes.
    #[must_use]
    pub fn routes(command: &Command) -> Side {
        match command {
            Command::Ping
            | Command::FetchSessions
            | Command::RevokeSessions(_)
            | Command::FetchMyWorkspaces
            | Command::CreateWorkspace { .. }
            | Command::CreateInvite { .. }
            | Command::FetchInvites { .. }
            | Command::RevokeInvite { .. }
            | Command::AcceptInvite { .. }
            | Command::FetchChannels { .. }
            | Command::CreateChannel { .. }
            | Command::CreateCategory { .. }
            | Command::SubscribeChannels { .. }
            | Command::SendMessage { .. }
            | Command::FetchProfiles { .. }
            | Command::FetchHistory { .. } => Side::Live,
            Command::Post { .. } => Side::Mock,
        }
    }

    fn send_to_mock(&mut self, id: CommandId, command: Command, now: Instant) {
        let inner = self.mock.send(command, now);
        self.ids.insert((Side::Mock, inner), id);
    }

    /// The app's id for `side`'s `inner` (forgotten once answered).
    fn app_id(&mut self, side: Side, inner: CommandId, answered: bool) -> Option<CommandId> {
        if answered {
            self.ids.remove(&(side, inner))
        } else {
            self.ids.get(&(side, inner)).copied()
        }
    }
}

impl Backend for HybridBackend {
    fn send(&mut self, command: Command, now: Instant) -> CommandId {
        let id = self.next_id;
        self.next_id += 1;
        match Self::routes(&command) {
            Side::Live => {
                let inner = self.live.send(command, now);
                self.ids.insert((Side::Live, inner), id);
            }
            Side::Mock if self.live.status().is_connected() => self.send_to_mock(id, command, now),
            Side::Mock => {
                self.held.push_back((id, command));
                self.events.push(Event::Queued(id));
            }
        }
        id
    }

    fn poll(&mut self, now: Instant) -> Vec<Event> {
        let mut out = std::mem::take(&mut self.events);
        for event in self.live.poll(now) {
            match event {
                Event::Queued(inner) => {
                    if let Some(id) = self.app_id(Side::Live, inner, false) {
                        out.push(Event::Queued(id));
                    }
                }
                Event::Reply(inner, result) => {
                    if let Some(id) = self.app_id(Side::Live, inner, true) {
                        out.push(Event::Reply(id, result));
                    }
                }
                Event::Status(status) => {
                    if status.is_connected() {
                        while let Some((id, command)) = self.held.pop_front() {
                            self.send_to_mock(id, command, now);
                        }
                    }
                    out.push(Event::Status(status));
                }
                other @ (Event::Welcome(_)
                | Event::UpdateRequired { .. }
                | Event::SignedOut(_)
                | Event::Pushed(_)) => out.push(other),
            }
        }
        for event in self.mock.poll(now) {
            match event {
                Event::Reply(inner, result) => {
                    if let Some(id) = self.app_id(Side::Mock, inner, true) {
                        out.push(Event::Reply(id, result));
                    }
                }
                Event::Queued(inner) => {
                    if let Some(id) = self.app_id(Side::Mock, inner, false) {
                        out.push(Event::Queued(id));
                    }
                }
                // The connection is the live one's.
                Event::Status(_)
                | Event::Welcome(_)
                | Event::UpdateRequired { .. }
                | Event::SignedOut(_)
                | Event::Pushed(_) => {}
            }
        }
        out
    }

    fn next_wake(&self) -> Option<Instant> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.live.status()
    }

    fn simulate(&mut self, simulation: Simulation, now: Instant) -> bool {
        match simulation {
            Simulation::RateLimit => self.mock.simulate(simulation, now),
            Simulation::Network(_) | Simulation::RestartServer => false,
        }
    }

    fn set_session(&mut self, token: Option<String>) {
        self.live.set_session(token);
    }

    fn retry_now(&mut self, now: Instant) {
        self.live.retry_now(now);
    }

    fn news(&self) -> Option<Arc<Notify>> {
        self.live.news()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::backend::{BackendError, Reply, RevokeTarget};

    fn post() -> Command {
        Command::Post {
            conversation: "general".to_owned(),
            text: "hi".to_owned(),
        }
    }

    #[test]
    fn commands_go_where_they_can_be_answered() {
        assert_eq!(HybridBackend::routes(&Command::Ping), Side::Live);
        assert_eq!(HybridBackend::routes(&Command::FetchSessions), Side::Live);
        assert_eq!(
            HybridBackend::routes(&Command::RevokeSessions(RevokeTarget::AllOthers)),
            Side::Live
        );
        assert_eq!(
            HybridBackend::routes(&Command::FetchChannels {
                workspace: "w".to_owned()
            }),
            Side::Live
        );
        assert_eq!(
            HybridBackend::routes(&Command::CreateCategory {
                workspace: "w".to_owned(),
                name: "Projects".to_owned()
            }),
            Side::Live
        );
        assert_eq!(HybridBackend::routes(&post()), Side::Mock);
        for messaging in [
            Command::SubscribeChannels {
                channels: vec!["c".to_owned()],
            },
            Command::SendMessage {
                channel: "c".to_owned(),
                text: "hi".to_owned(),
            },
            Command::FetchProfiles {
                ids: vec!["p".to_owned()],
            },
            Command::FetchHistory {
                channel: "c".to_owned(),
                anchor: crate::backend::HistoryAnchor::Latest,
                limit: 0,
            },
        ] {
            assert_eq!(
                HybridBackend::routes(&messaging),
                Side::Live,
                "{messaging:?}"
            );
        }
    }

    /// Nothing listens here: the live side never connects.
    fn unreachable_server() -> HybridBackend {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        HybridBackend::new(LiveBackend::start(&format!("http://127.0.0.1:{port}")).unwrap())
    }

    #[test]
    fn posts_wait_for_the_real_connection() {
        let mut hybrid = unreachable_server();
        let now = Instant::now();
        let id = hybrid.send(post(), now);
        assert_eq!(hybrid.poll(now), vec![Event::Queued(id)]);
        assert_eq!(hybrid.next_wake(), None, "nothing went to the mock");
        assert!(!hybrid.status().is_connected());
    }

    #[test]
    fn only_the_rate_limit_is_simulated() {
        let mut hybrid = unreachable_server();
        let now = Instant::now();
        assert!(!hybrid.simulate(Simulation::RestartServer, now));
        assert!(!hybrid.simulate(Simulation::Network(crate::backend::Network::Offline), now));
        assert!(hybrid.simulate(Simulation::RateLimit, now));
    }

    #[tokio::test]
    async fn once_connected_held_posts_go_to_the_mock_and_ping_goes_live() {
        use futures_util::{SinkExt as _, StreamExt as _};
        use kizuna_contract_envelope::v1::reply;
        use kizuna_contract_envelope::{Any, Body, Welcome, decode, encode, frame};
        use tokio_tungstenite::tungstenite::Message;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let mut hybrid = HybridBackend::new(LiveBackend::start(&base).unwrap());
        let held = hybrid.send(post(), Instant::now());

        let (tcp, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let _hello = ws.next().await;
        let welcome = Welcome {
            heartbeat_interval_ms: 25_000,
            ..Welcome::default()
        };
        ws.send(Message::Binary(
            encode(&frame(Body::Welcome(welcome))).into(),
        ))
        .await
        .unwrap();

        let news = hybrid.news().unwrap();
        let mut seen = Vec::new();
        let mut ping = None;
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let now = Instant::now();
                for event in hybrid.poll(now) {
                    if matches!(event, Event::Status(Status::Connected { .. })) && ping.is_none() {
                        ping = Some(hybrid.send(Command::Ping, now));
                        let Some(Ok(Message::Binary(bytes))) = ws.next().await else {
                            panic!("the ping goes live")
                        };
                        let Some(Body::Command(c)) = decode(&bytes).unwrap().body else {
                            panic!("a command")
                        };
                        let ok = kizuna_contract_envelope::Reply {
                            req_id: c.req_id,
                            result: Some(reply::Result::Ok(Any::default())),
                        };
                        ws.send(Message::Binary(encode(&frame(Body::Reply(ok))).into()))
                            .await
                            .unwrap();
                    }
                    seen.push(event);
                }
                let replies = seen
                    .iter()
                    .filter(|e| matches!(e, Event::Reply(..)))
                    .count();
                if replies == 2 {
                    return;
                }
                let wake = hybrid.next_wake().map_or(Duration::from_millis(50), |at| {
                    at.saturating_duration_since(Instant::now())
                });
                let _ = tokio::time::timeout(wake, news.notified()).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out; saw {seen:?}"));

        assert!(seen.contains(&Event::Queued(held)));
        assert!(
            seen.iter()
                .any(|e| matches!(e, Event::Reply(id, Ok(Reply::Posted { .. })) if *id == held)),
            "{seen:?}"
        );
        assert!(seen.contains(&Event::Reply(ping.unwrap(), Ok(Reply::Pong))));
        assert!(
            !seen
                .iter()
                .any(|e| matches!(e, Event::Reply(_, Err(BackendError::Server(_))))),
            "{seen:?}"
        );
    }
}
