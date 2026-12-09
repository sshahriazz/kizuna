//! The hybrid backend: where each command goes, and what the mock and
//! the live side answer.

use std::time::Duration;

use super::*;
use crate::clock::at_now;
use kizuna_client_core::backend::{
    BackendError, ConversationCommand, Id, IdentityCommand, MessagingCommand, MessagingReply,
    Reply, RevokeTarget,
};

fn post() -> Command {
    Command::Messaging(MessagingCommand::Post {
        conversation: "general".to_owned(),
        text: "hi".to_owned(),
    })
}

#[test]
fn commands_go_where_they_can_be_answered() {
    assert_eq!(HybridBackend::routes(&Command::Ping), Side::Live);
    assert_eq!(
        HybridBackend::routes(&Command::Identity(IdentityCommand::FetchSessions)),
        Side::Live
    );
    assert_eq!(
        HybridBackend::routes(&Command::Identity(IdentityCommand::RevokeSessions(
            RevokeTarget::AllOthers
        ))),
        Side::Live
    );
    assert_eq!(
        HybridBackend::routes(&Command::Conversation(ConversationCommand::FetchChannels {
            workspace: Id::from_bytes([1; 16])
        })),
        Side::Live
    );
    assert_eq!(
        HybridBackend::routes(&Command::Conversation(
            ConversationCommand::CreateCategory {
                workspace: Id::from_bytes([1; 16]),
                name: "Projects".to_owned()
            }
        )),
        Side::Live
    );
    assert_eq!(HybridBackend::routes(&post()), Side::Mock);
    for messaging in [
        Command::Messaging(MessagingCommand::SubscribeChannels {
            channels: vec![Id::from_bytes([2; 16])],
        }),
        Command::Messaging(MessagingCommand::SendMessage {
            channel: Id::from_bytes([2; 16]),
            text: "hi".to_owned(),
        }),
        Command::Identity(IdentityCommand::FetchProfiles {
            ids: vec![Id::from_bytes([3; 16])],
        }),
        Command::Messaging(MessagingCommand::FetchHistory {
            channel: Id::from_bytes([2; 16]),
            anchor: kizuna_client_core::backend::HistoryAnchor::Latest,
            limit: 0,
        }),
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
    let now = at_now();
    let id = hybrid.send(post(), now);
    assert_eq!(hybrid.poll(now), vec![Event::Queued(id)]);
    assert_eq!(hybrid.next_wake(), None, "nothing went to the mock");
    assert!(!hybrid.status().is_connected());
}

#[test]
fn an_unknown_command_can_t_be_sent_again() {
    let mut hybrid = unreachable_server();
    let now = at_now();
    hybrid.resend(42, Command::Ping, now);
    assert_eq!(
        hybrid.poll(now),
        vec![Event::Reply(
            42,
            Err(BackendError::Refused(Refusal::NotResent))
        )]
    );
    // Waiting for the connection: left to its first answer.
    let id = hybrid.send(post(), now);
    hybrid.resend(id, post(), now);
    assert_eq!(hybrid.poll(now), vec![Event::Queued(id)]);
}

/// Slice 6.3: a refused command goes again to the side that answered
/// it, under its id there: live with the same idempotency key, and the
/// mock's posts once.
#[tokio::test]
async fn a_refused_command_is_sent_again_to_its_side_with_its_key() {
    use futures_util::{SinkExt as _, StreamExt as _};
    use kizuna_contract_envelope::v1::reply;
    use kizuna_contract_envelope::{Any, Body, ErrorCode, Welcome, decode, encode, frame};
    use tokio_tungstenite::tungstenite::Message;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut hybrid = HybridBackend::new(LiveBackend::start(&base).unwrap());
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
    let mut until = async |hybrid: &mut HybridBackend, want: &dyn Fn(&Event) -> bool| {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                for event in hybrid.poll(at_now()) {
                    let hit = want(&event);
                    seen.push(event);
                    if hit {
                        return;
                    }
                }
                let _ = tokio::time::timeout(Duration::from_millis(50), news.notified()).await;
            }
        })
        .await
        .expect("in time");
    };
    until(&mut hybrid, &|e| {
        matches!(e, Event::Status(Status::Connected { .. }))
    })
    .await;

    // Live: refused, then sent again with the same key.
    let id = hybrid.send(Command::Ping, at_now());
    let read = async |ws: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>| loop {
        let Some(Ok(Message::Binary(bytes))) = ws.next().await else {
            panic!("a frame")
        };
        if let Some(Body::Command(c)) = decode(&bytes).unwrap().body {
            return c;
        }
    };
    let first = read(&mut ws).await;
    let refusal = kizuna_contract_envelope::Reply {
        req_id: first.req_id,
        result: Some(reply::Result::Error(kizuna_contract_envelope::Error {
            code: ErrorCode::Unavailable.into(),
            message: "Not now".to_owned(),
            ..kizuna_contract_envelope::Error::default()
        })),
    };
    ws.send(Message::Binary(encode(&frame(Body::Reply(refusal))).into()))
        .await
        .unwrap();
    until(
        &mut hybrid,
        &|e| matches!(e, Event::Reply(r, Err(_)) if *r == id),
    )
    .await;
    hybrid.resend(id, Command::Ping, at_now());
    let again = read(&mut ws).await;
    assert_eq!(again.req_id, first.req_id);
    assert_eq!(again.idempotency_key, first.idempotency_key, "the same key");
    let ok = kizuna_contract_envelope::Reply {
        req_id: again.req_id,
        result: Some(reply::Result::Ok(Any::default())),
    };
    ws.send(Message::Binary(encode(&frame(Body::Reply(ok))).into()))
        .await
        .unwrap();
    until(&mut hybrid, &|e| *e == Event::Reply(id, Ok(Reply::Pong))).await;

    // The mock: a post refused for going too fast, sent again later.
    let t = at_now();
    assert!(hybrid.simulate(Simulation::RateLimit, t));
    let post_id = hybrid.send(post(), t);
    let later = t + Duration::from_secs(1);
    assert!(matches!(
        hybrid.poll(later).as_slice(),
        [Event::Reply(r, Err(e))] if *r == post_id && e.is_rate_limited()
    ));
    let after = t + kizuna_client_core::backend::RATE_LIMIT_FOR + Duration::from_secs(1);
    hybrid.resend(post_id, post(), after);
    let posted = hybrid.poll(after + Duration::from_secs(1));
    assert!(
        matches!(
            posted.as_slice(),
            [Event::Reply(r, Ok(Reply::Messaging(MessagingReply::Posted { .. })))] if *r == post_id
        ),
        "{posted:?}"
    );
}

#[test]
fn only_the_rate_limit_is_simulated() {
    let mut hybrid = unreachable_server();
    let now = at_now();
    assert!(!hybrid.simulate(Simulation::RestartServer, now));
    assert!(!hybrid.simulate(
        Simulation::Network(kizuna_client_core::backend::Network::Offline),
        now
    ));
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
    let held = hybrid.send(post(), at_now());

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
            let now = at_now();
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
                at.saturating_duration_since(at_now())
            });
            let _ = tokio::time::timeout(wake, news.notified()).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out; saw {seen:?}"));

    assert!(seen.contains(&Event::Queued(held)));
    assert!(
        seen.iter().any(|e| matches!(
            e,
            Event::Reply(id, Ok(Reply::Messaging(MessagingReply::Posted { .. }))) if *id == held
        )),
        "{seen:?}"
    );
    assert!(seen.contains(&Event::Reply(ping.unwrap(), Ok(Reply::Pong))));
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, Event::Reply(_, Err(e)) if !e.is_rate_limited())),
        "{seen:?}"
    );
}
