//! The live backend against a scripted gateway: each test accepts the
//! client's connections itself and plays the server's part.

use std::time::{Duration, Instant};

use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Control, Error, ErrorCode, Heartbeat, Message as _, Reconnect, Reply as WireReply,
    UpdateRequired,
};

use super::test_gateway::{
    accept, admit, connected, gateway, next_tcp, ok, read, read_command, until, welcome, write,
};
use super::*;
use crate::clock::at_now;
use kizuna_client_core::backend::{
    ApiError, BackendError, Id, MessagingCommand, MessagingReply, Reply, SendOptions, ServerInfo,
    SessionStart,
};
use kizuna_client_protocol::connection::PING_BIT;

#[tokio::test]
async fn it_says_hello_then_answers_pings() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_as(&base, "1.2.3").unwrap();
    assert_eq!(backend.status(), Status::Connecting);
    let mut ws = accept(&mut conns).await;
    let Body::Hello(hello) = read(&mut ws).await else {
        panic!("hello first")
    };
    assert_eq!(hello.client_version, "1.2.3");
    write(&mut ws, welcome(25_000)).await;

    let seen = until(&mut backend, connected).await;
    assert!(seen.contains(&Event::Welcome(ServerInfo {
        server_version: "0.9.0".to_owned(),
        protocol: 0,
        min_client_version: "0.1.0".to_owned(),
        heartbeat_interval: Duration::from_secs(25),
        session_id: "ab01".to_owned(),
        principal_id: None,
        start: SessionStart::New,
        presence_kept: false,
    })));
    assert!(backend.status().is_connected());
    assert!(hello.session_token.is_empty(), "signed out");

    let id = backend.send(Command::Ping, at_now());
    let command = read_command(&mut ws).await;
    assert_eq!(command.req_id, id);
    assert_eq!(command.r#type, "gateway.ping");
    assert_eq!(command.idempotency_key.len(), 16);
    write(&mut ws, ok(id)).await;
    let seen = until(&mut backend, |e| matches!(e, Event::Reply(..))).await;
    assert_eq!(seen.last(), Some(&Event::Reply(id, Ok(Reply::Pong))));
}

/// O4: the key it names for a command is the one it goes with; a send
/// kept from an earlier run goes under that run's key.
#[tokio::test]
async fn it_names_its_keys_and_sends_under_a_kept_one() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    let id = backend.send(Command::Ping, at_now());
    let sent = read_command(&mut ws).await;
    assert_eq!(
        backend.key(id).map(|k| k.0.to_vec()),
        Some(sent.idempotency_key)
    );
    assert_eq!(backend.key(id + 1), None, "never sent");

    let earlier = IdempotencyKey([9; 16]);
    let kept = backend.send_keyed(Command::Ping, earlier, at_now());
    let sent = read_command(&mut ws).await;
    assert_eq!((sent.req_id, sent.idempotency_key), (kept, vec![9; 16]));
    assert_eq!(backend.key(kept), Some(earlier));
}

#[tokio::test]
async fn commands_wait_while_connecting_and_go_out_once_connected() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    let id = backend.send(Command::Ping, at_now());
    until(&mut backend, |e| *e == Event::Queued(id)).await;

    admit(&mut ws, 25_000).await;
    assert_eq!(read_command(&mut ws).await.req_id, id);
}

#[tokio::test]
async fn a_dropped_connection_comes_back_and_sends_again() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    let id = backend.send(Command::Ping, at_now());
    let first = read_command(&mut ws).await;
    drop(ws); // no answer

    let seen = until(&mut backend, |e| {
        matches!(e, Event::Status(Status::Reconnecting { .. }))
    })
    .await;
    assert!(matches!(
        seen.last(),
        Some(Event::Status(Status::Reconnecting { attempt: 1, .. }))
    ));
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    let again = read_command(&mut ws).await;
    assert_eq!(again.req_id, id);
    assert_eq!(again.idempotency_key, first.idempotency_key, "the same key");
    write(&mut ws, ok(id)).await;
    until(&mut backend, |e| *e == Event::Reply(id, Ok(Reply::Pong))).await;
}

/// Slice 6.3: Retry sends a refused command again under its id, with the
/// same idempotency key, so a send that did commit is answered with its
/// first result; an id never sent can't be sent again.
#[tokio::test]
async fn a_refused_send_is_retried_with_its_own_key() {
    use kizuna_contract_messaging as messaging;

    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    let send = Command::Messaging(MessagingCommand::SendMessage {
        channel: Id::from_bytes([4u8; 16]),
        text: "hello".to_owned(),
        options: SendOptions::default(),
    });
    let id = backend.send(send.clone(), at_now());
    let other = backend.send(Command::Ping, at_now());
    let first = read_command(&mut ws).await;
    assert_eq!(first.req_id, id);
    assert_eq!(first.idempotency_key.len(), 16);
    let ping = read_command(&mut ws).await;
    assert_ne!(ping.idempotency_key, first.idempotency_key, "a key each");
    let unavailable = Error {
        code: ErrorCode::Unavailable.into(),
        message: "The server couldn't take it just now.".to_owned(),
        retry_after_ms: 0,
        error_id: "e".to_owned(),
    };
    write(
        &mut ws,
        Body::Reply(WireReply {
            req_id: id,
            result: Some(reply::Result::Error(unavailable)),
        }),
    )
    .await;
    write(&mut ws, ok(other)).await;
    until(&mut backend, |e| *e == Event::Reply(other, Ok(Reply::Pong))).await;

    // Retry: the same id, the same key, the same request. Sent again
    // while it is on its way, it is left to its first answer (the ping
    // after it is the next thing out).
    backend.resend(id, send.clone(), at_now());
    backend.resend(id, send.clone(), at_now());
    let after = backend.send(Command::Ping, at_now());
    let again = read_command(&mut ws).await;
    assert_eq!(again.req_id, id);
    assert_eq!(again.idempotency_key, first.idempotency_key, "the same key");
    assert_eq!(again.payload, first.payload);
    assert_eq!(read_command(&mut ws).await.req_id, after, "once");
    // The server's stored result (the first did commit).
    let sent = messaging::MessageSent {
        id: [3u8; 16].to_vec(),
        seq: 7,
        created_at_ms: 1_700,
        channel_id: Vec::new(),
        ..messaging::MessageSent::default()
    };
    write(
        &mut ws,
        Body::Reply(WireReply {
            req_id: id,
            result: Some(reply::Result::Ok(Any {
                type_url: messaging::MESSAGE_SENT_TYPE.into(),
                value: sent.encode_to_vec(),
            })),
        }),
    )
    .await;
    let seen = until(
        &mut backend,
        |e| matches!(e, Event::Reply(r, _) if *r == id),
    )
    .await;
    assert_eq!(
        seen.last(),
        Some(&Event::Reply(
            id,
            Ok(Reply::Messaging(MessagingReply::MessageSent {
                id: Id::from_bytes([3u8; 16]),
                seq: 7,
                created_at_ms: 1_700,
                channel: Id::from_bytes([4u8; 16]),
                next_post_at_ms: None,
            }))
        ))
    );

    // Never sent: refused here.
    backend.resend(999, send, at_now());
    let seen = until(&mut backend, |e| matches!(e, Event::Reply(999, _))).await;
    assert_eq!(
        seen.last(),
        Some(&Event::Reply(
            999,
            Err(BackendError::Refused(Refusal::NotResent))
        ))
    );
}

#[tokio::test]
async fn a_draining_server_is_left_and_come_back_to() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
    let reconnect = Control {
        action: Some(control::Action::Reconnect(Reconnect { after_ms: 50 })),
    };
    write(&mut ws, Body::Control(reconnect)).await;
    let seen = until(&mut backend, |e| {
        matches!(e, Event::Status(Status::Reconnecting { .. }))
    })
    .await;
    let Some(Event::Status(Status::Reconnecting { retry_at, .. })) = seen.last() else {
        unreachable!()
    };
    assert!(
        *retry_at <= at_now() + Duration::from_millis(50),
        "within after_ms"
    );
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
}

#[tokio::test]
async fn heartbeats_and_pings_go_out_and_a_silent_server_is_left() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 100).await;
    until(&mut backend, connected).await;

    assert!(matches!(read(&mut ws).await, Body::Heartbeat(_)));
    let Body::Command(ping) = read(&mut ws).await else {
        panic!("a ping after the heartbeat")
    };
    assert_ne!(ping.req_id & PING_BIT, 0);
    assert!(ping.idempotency_key.is_empty());
    write(&mut ws, ok(ping.req_id)).await;
    until(&mut backend, connected).await; // the round trip, measured again

    // Now the server says nothing: gone within 2½ heartbeats.
    let silent = Instant::now();
    until(&mut backend, |e| {
        matches!(e, Event::Status(Status::Reconnecting { .. }))
    })
    .await;
    assert!(silent.elapsed() < Duration::from_secs(2));
    drop(ws);
}

#[tokio::test]
async fn a_server_heartbeat_keeps_it_alive() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 50).await;
    until(&mut backend, connected).await;
    for _ in 0..10 {
        write(&mut ws, Body::Heartbeat(Heartbeat::default())).await;
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let events = backend.poll(at_now());
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Status(Status::Reconnecting { .. }))),
        "{events:?}"
    );
}

#[tokio::test]
async fn rate_limited_and_failed_commands_say_why() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    let limited = backend.send(Command::Ping, at_now());
    let unavailable = backend.send(
        Command::Messaging(MessagingCommand::FetchScheduled),
        at_now(),
    );
    for (id, code, retry_after_ms) in [
        (limited, ErrorCode::RateLimited, 1500),
        (unavailable, ErrorCode::Unavailable, 0),
    ] {
        assert_eq!(read_command(&mut ws).await.req_id, id);
        let error = Error {
            code: code.into(),
            message: "This server can't do that yet".to_owned(),
            retry_after_ms,
            error_id: "e".to_owned(),
        };
        let answer = WireReply {
            req_id: id,
            result: Some(reply::Result::Error(error)),
        };
        write(&mut ws, Body::Reply(answer)).await;
    }
    let seen = until(
        &mut backend,
        |e| matches!(e, Event::Reply(id, _) if *id == unavailable),
    )
    .await;
    // Code, words, wait and error id all arrive (C7).
    let why = "This server can't do that yet";
    assert!(
        seen.contains(&Event::Reply(
            limited,
            Err(BackendError::Api(
                ApiError::new(ErrorCode::RateLimited, why)
                    .with_retry_after(Duration::from_millis(1500))
                    .with_error_id("e")
            ))
        ))
    );
    assert_eq!(
        seen.last(),
        Some(&Event::Reply(
            unavailable,
            Err(BackendError::Api(
                ApiError::new(ErrorCode::Unavailable, why).with_error_id("e")
            ))
        ))
    );
}

#[tokio::test]
async fn a_build_too_old_stops_until_retry() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    assert!(matches!(read(&mut ws).await, Body::Hello(_)));
    let update = Control {
        action: Some(control::Action::UpdateRequired(UpdateRequired {
            min_client_version: "9.0.0".to_owned(),
            release_url: "https://example.test/r".to_owned(),
            protocol: 0,
        })),
    };
    write(&mut ws, Body::Control(update)).await;
    until(&mut backend, |e| {
        *e == Event::UpdateRequired {
            min_client_version: "9.0.0".to_owned(),
            release_url: "https://example.test/r".to_owned(),
        }
    })
    .await;
    drop(ws);
    let quiet = tokio::time::timeout(Duration::from_millis(600), conns.recv()).await;
    assert!(quiet.is_err(), "no new attempt by itself");

    backend.retry_now(at_now());
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
}

#[tokio::test]
async fn a_busy_server_is_believed_about_when_to_come_back() {
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};

    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let refuse = |_: &Request, _: Response| -> Result<Response, ErrorResponse> {
        let mut busy = ErrorResponse::new(None);
        *busy.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::TOO_MANY_REQUESTS;
        busy.headers_mut()
            .insert("retry-after", "3".parse().unwrap());
        Err(busy)
    };
    let tcp = next_tcp(&mut conns).await;
    let _ = tokio_tungstenite::accept_hdr_async(tcp, refuse).await;
    let seen = until(&mut backend, |e| {
        matches!(e, Event::Status(Status::Reconnecting { .. }))
    })
    .await;
    let Some(Event::Status(Status::Reconnecting { retry_at, .. })) = seen.last() else {
        unreachable!()
    };
    let wait = retry_at.saturating_duration_since(at_now());
    assert!(
        wait > Duration::from_millis(2500) && wait <= Duration::from_secs(4),
        "{wait:?}"
    );

    // Retry doesn't wait.
    backend.retry_now(at_now());
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
}

/// C10 review: a server that stops reading can't hold the socket thread.
/// The server keeps talking (so the silence check never fires) but reads
/// nothing; big sends fill the socket's buffers, the next write stalls
/// past its limit (one heartbeat), and the connection is lost and comes
/// back.
#[tokio::test]
async fn a_server_that_stops_reading_is_left_and_come_back_to() {
    use futures_util::SinkExt as _;
    use kizuna_contract_envelope::{encode, frame};
    use tokio_tungstenite::tungstenite::Message;

    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 200).await;
    until(&mut backend, connected).await;
    let talking = tokio::spawn(async move {
        let beat = encode(&frame(Body::Heartbeat(Heartbeat::default())));
        while ws.send(Message::Binary(beat.clone().into())).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });

    // 24 MiB: more than both ends' socket buffers hold.
    let big = "x".repeat(1 << 20);
    for _ in 0..24 {
        let send = Command::Messaging(MessagingCommand::SendMessage {
            channel: Id::from_bytes([4u8; 16]),
            text: big.clone(),
            options: SendOptions::default(),
        });
        backend.send(send, at_now());
    }
    let stalled = Instant::now();
    until(&mut backend, |e| {
        matches!(e, Event::Status(Status::Reconnecting { .. }))
    })
    .await;
    assert!(stalled.elapsed() < Duration::from_secs(3));
    talking.abort();

    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
}

#[test]
fn only_server_addresses_start() {
    assert!(LiveBackend::start("ftp://example.test").is_err());
    assert!(LiveBackend::start("example.test").is_err());
}
