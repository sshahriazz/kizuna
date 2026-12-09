//! The live backend against a scripted gateway: each test accepts the
//! client's connections itself and plays the server's part.

use std::time::{Duration, Instant};

use kizuna_contract_envelope::v1::{control, reply};
use kizuna_contract_envelope::{
    Any, Body, Control, Error, ErrorCode, Heartbeat, Reconnect, Reply as WireReply, SignedOut,
    SignedOutReason as WireReason, UpdateRequired, Welcome, decode, encode, frame,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use super::*;
use crate::clock::at_now;
use kizuna_client_core::backend::ApiError;

/// The id these 16 bytes are, typed by where it goes.
fn id<T>(bytes: &[u8; 16]) -> Id<T> {
    Id::from_bytes(*bytes)
}

type Server = WebSocketStream<TcpStream>;

/// The server's `FORBIDDEN`, in its words (no error id: the tests' frames
/// leave it out).
fn forbidden(why: &str) -> Result<Reply, BackendError> {
    Err(BackendError::Api(ApiError::new(ErrorCode::Forbidden, why)))
}

/// A gateway that hands each new TCP connection to the test.
pub(super) async fn gateway() -> (String, mpsc::UnboundedReceiver<TcpStream>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            if tx.send(tcp).is_err() {
                return;
            }
        }
    });
    (base, rx)
}

async fn next_tcp(conns: &mut mpsc::UnboundedReceiver<TcpStream>) -> TcpStream {
    tokio::time::timeout(Duration::from_secs(5), conns.recv())
        .await
        .expect("the client connects")
        .unwrap()
}

/// The next connection, upgraded.
pub(super) async fn accept(conns: &mut mpsc::UnboundedReceiver<TcpStream>) -> Server {
    tokio_tungstenite::accept_async(next_tcp(conns).await)
        .await
        .unwrap()
}

pub(super) async fn read(ws: &mut Server) -> Body {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("the client says something")
            .expect("open")
            .expect("readable");
        if let Message::Binary(bytes) = message {
            return decode(&bytes).unwrap().body.unwrap();
        }
    }
}

/// The next command the client sends (heartbeats and its own pings skipped).
async fn read_command(ws: &mut Server) -> kizuna_contract_envelope::Command {
    loop {
        if let Body::Command(c) = read(ws).await
            && c.req_id & PING_BIT == 0
        {
            return c;
        }
    }
}

pub(super) async fn write(ws: &mut Server, body: Body) {
    ws.send(Message::Binary(encode(&frame(body)).into()))
        .await
        .unwrap();
}

pub(super) fn welcome(heartbeat_ms: u32) -> Body {
    Body::Welcome(Welcome {
        protocol: 0,
        server_version: "0.9.0".to_owned(),
        min_client_version: "0.1.0".to_owned(),
        heartbeat_interval_ms: heartbeat_ms,
        session_id: vec![0xab, 0x01],
        resync: false,
        principal_id: vec![],
        resume_token: vec![],
        resumed: false,
    })
}

/// Reads Hello, answers Welcome.
async fn admit(ws: &mut Server, heartbeat_ms: u32) {
    assert!(matches!(read(ws).await, Body::Hello(_)));
    write(ws, welcome(heartbeat_ms)).await;
}

fn ok(req_id: u64) -> Body {
    Body::Reply(WireReply {
        req_id,
        result: Some(reply::Result::Ok(Any::default())),
    })
}

/// Polls until an event matches; everything seen, oldest first.
pub(super) async fn until(
    backend: &mut LiveBackend,
    wanted: impl Fn(&Event) -> bool,
) -> Vec<Event> {
    let news = backend.news().unwrap();
    let mut seen = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            for event in backend.poll(at_now()) {
                let hit = wanted(&event);
                seen.push(event);
                if hit {
                    return;
                }
            }
            news.notified().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out; saw {seen:?}"));
    seen
}

pub(super) fn connected(e: &Event) -> bool {
    matches!(e, Event::Status(Status::Connected { .. }))
}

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
    let send = Command::SendMessage {
        channel: Id::from_bytes([4u8; 16]),
        text: "hello".to_owned(),
    };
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
            Ok(Reply::MessageSent {
                id: Id::from_bytes([3u8; 16]),
                seq: 7,
                created_at_ms: 1_700,
            })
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
        Command::Post {
            conversation: "c".to_owned(),
            text: "hi".to_owned(),
        },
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

#[test]
fn only_server_addresses_start() {
    assert!(LiveBackend::start("ftp://example.test").is_err());
    assert!(LiveBackend::start("example.test").is_err());
}

#[test]
fn backoff_is_jittered_and_capped() {
    for attempt in [1, 2, 5, 30] {
        let ceiling = (BACKOFF_BASE * (1 << attempt.min(16))).min(BACKOFF_MAX);
        for _ in 0..50 {
            assert!(backoff(attempt) <= ceiling);
        }
    }
    let spread_out: std::collections::HashSet<_> = (0..20).map(|_| backoff(8)).collect();
    assert!(spread_out.len() > 1, "clients don't all come back at once");
}

async fn hello_token(ws: &mut Server) -> Vec<u8> {
    let Body::Hello(hello) = read(ws).await else {
        panic!("hello first")
    };
    hello.session_token
}

#[tokio::test]
async fn a_session_goes_in_hello_and_signing_in_reconnects_with_it() {
    let (base, mut conns) = gateway().await;
    let mut backend =
        LiveBackend::start_with(&base, "1.2.3", Some("kzs_first".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_first");
    let mut signed_in = welcome(25_000);
    if let Body::Welcome(w) = &mut signed_in {
        w.principal_id = (1..=16).collect();
    }
    write(&mut ws, signed_in).await;
    let seen = until(&mut backend, connected).await;
    let Some(Event::Welcome(info)) = seen.iter().find(|e| matches!(e, Event::Welcome(_))) else {
        panic!("welcome, saw {seen:?}")
    };
    assert_eq!(
        info.principal_id.map(|p| p.to_string()).as_deref(),
        Some("01020304-0506-0708-090a-0b0c0d0e0f10")
    );

    // A new session: the connection opens again with it.
    backend.set_session(Some("kzs_second".to_owned()));
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_second");
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;
}

#[tokio::test]
async fn a_session_the_server_refuses_signs_out_and_reconnects_without_it() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_old".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_old");
    write(
        &mut ws,
        Body::Control(Control {
            action: Some(control::Action::SignedOut(SignedOut {
                reason: WireReason::Expired.into(),
            })),
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::SignedOut(_))).await;
    assert_eq!(
        seen.last(),
        Some(&Event::SignedOut(SignedOutReason::Expired))
    );

    // Straight back, signed out (ping only).
    let mut ws = accept(&mut conns).await;
    assert!(hello_token(&mut ws).await.is_empty());
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;

    // Revoked mid-session (3.3 pushes it): the same.
    backend.set_session(Some("kzs_new".to_owned()));
    let mut ws = accept(&mut conns).await;
    assert_eq!(hello_token(&mut ws).await, b"kzs_new");
    write(&mut ws, welcome(25_000)).await;
    until(&mut backend, connected).await;
    write(
        &mut ws,
        Body::Control(Control {
            action: Some(control::Action::SignedOut(SignedOut {
                reason: WireReason::Revoked.into(),
            })),
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::SignedOut(_))).await;
    assert_eq!(
        seen.last(),
        Some(&Event::SignedOut(SignedOutReason::Revoked))
    );
    let mut ws = accept(&mut conns).await;
    assert!(hello_token(&mut ws).await.is_empty());
}

#[tokio::test]
async fn sessions_are_fetched_and_revoked_and_pushes_arrive() {
    use kizuna_contract_envelope::Event as WireEvent;
    use kizuna_contract_identity::sessions::{self, Message as _};

    use kizuna_client_core::backend::{DeviceSession, Platform, Push, RevokeTarget};

    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_me".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, 25_000).await;
    until(&mut backend, connected).await;
    let mac = [1u8; 16];
    let pc: Vec<u8> = (0..16).collect();

    let fetch = backend.send(Command::FetchSessions, at_now());
    let asked = read_command(&mut ws).await;
    assert_eq!(asked.r#type, sessions::FETCH_SESSIONS);
    let list = sessions::SessionList {
        sessions: vec![sessions::Session {
            id: mac.to_vec(),
            device_name: "Mac".into(),
            platform: sessions::Platform::Macos.into(),
            app_version: "0.4.2".into(),
            last_seen_at_ms: 1_000,
            is_current: true,
            ..Default::default()
        }],
    };
    write(
        &mut ws,
        Body::Reply(WireReply {
            req_id: asked.req_id,
            result: Some(reply::Result::Ok(Any {
                type_url: sessions::SESSION_LIST_TYPE.to_owned(),
                value: list.encode_to_vec(),
            })),
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::Reply(..))).await;
    let mac_id = Id::parse("01010101-0101-0101-0101-010101010101").unwrap();
    assert_eq!(
        seen.last(),
        Some(&Event::Reply(
            fetch,
            Ok(Reply::Sessions(vec![DeviceSession {
                id: mac_id,
                device_name: "Mac".into(),
                platform: Platform::Macos,
                app_version: "0.4.2".into(),
                place: String::new(),
                last_seen_at_ms: 1_000,
                is_current: true,
            }]))
        ))
    );

    // Revoke one: its id goes as 16 bytes.
    let pc_id = Id::parse("00010203-0405-0607-0809-0a0b0c0d0e0f").unwrap();
    let revoke = backend.send(Command::RevokeSessions(RevokeTarget::One(pc_id)), at_now());
    let asked = read_command(&mut ws).await;
    assert_eq!(asked.r#type, sessions::REVOKE_SESSION);
    assert!(!asked.idempotency_key.is_empty());
    assert_eq!(
        sessions::RevokeSession::decode(asked.payload.as_slice())
            .unwrap()
            .target,
        Some(sessions::Target::SessionId(pc.clone()))
    );
    write(
        &mut ws,
        Body::Reply(WireReply {
            req_id: asked.req_id,
            result: Some(reply::Result::Ok(Any {
                type_url: sessions::SESSIONS_REVOKED_TYPE.to_owned(),
                value: sessions::SessionsRevoked { revoked: 1 }.encode_to_vec(),
            })),
        }),
    )
    .await;
    // …and the server pushes the news.
    write(
        &mut ws,
        Body::Event(WireEvent {
            session_seq: 1,
            r#type: sessions::SESSION_REVOKED.to_owned(),
            payload: sessions::SessionRevoked { session_id: pc }.encode_to_vec(),
            ..WireEvent::default()
        }),
    )
    .await;
    write(
        &mut ws,
        Body::Event(WireEvent {
            session_seq: 2,
            r#type: "something.newer".to_owned(),
            ..WireEvent::default()
        }),
    )
    .await;
    let seen = until(&mut backend, |e| matches!(e, Event::Pushed(_))).await;
    assert!(seen.contains(&Event::Reply(revoke, Ok(Reply::SessionsRevoked(1)))));
    assert_eq!(
        seen.last(),
        Some(&Event::Pushed(Push::SessionRevoked { id: pc_id }))
    );

    // An answer of the wrong type isn't believed.
    let all = backend.send(Command::RevokeSessions(RevokeTarget::AllOthers), at_now());
    let asked = read_command(&mut ws).await;
    assert_eq!(
        sessions::RevokeSession::decode(asked.payload.as_slice())
            .unwrap()
            .target,
        Some(sessions::Target::AllOthers(true))
    );
    write(&mut ws, ok(asked.req_id)).await;
    let seen = until(&mut backend, |e| matches!(e, Event::Reply(..))).await;
    assert!(matches!(
        seen.last(),
        Some(Event::Reply(id, Err(BackendError::NotUnderstood))) if *id == all
    ));
}

/// Slice 4.1: workspaces in and out of the wire.
#[test]
fn workspaces_are_read_from_the_wire() {
    use kizuna_contract_directory as directory;
    let id = [7u8; 16];
    let owner = [9u8; 16];
    let general = [3u8; 16];
    let made = directory::Workspace {
        id: id.to_vec(),
        slug: "book-club".into(),
        name: "Book club".into(),
        kind: directory::Kind::Community.into(),
        owner_id: owner.to_vec(),
        default_channel: Some(directory::Channel {
            id: general.to_vec(),
            name: "general".into(),
        }),
        member_count: 1,
        me: Some(directory::Membership { joined_at_ms: 42 }),
        created_at_ms: 41,
        visibility: directory::Visibility::Public.into(),
        ..directory::Workspace::default()
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let create = Command::CreateWorkspace {
        name: "Book club".into(),
        kind: WorkspaceKind::Community,
    };
    let Ok(Reply::WorkspaceCreated(w)) =
        result(&create, ok(directory::WORKSPACE_TYPE, made.encode_to_vec()))
    else {
        panic!("the workspace")
    };
    assert_eq!(w.id, Id::from_bytes(id));
    assert_eq!(w.owner_id, Id::from_bytes(owner));
    assert_eq!(w.kind, WorkspaceKind::Community);
    assert_eq!(
        w.default_channel,
        Some(ChannelRef {
            id: Id::from_bytes(general),
            name: "general".into()
        })
    );
    assert_eq!((w.created_at_ms, w.joined_at_ms), (41, 42));
    assert_eq!(w.visibility, WorkspaceVisibility::Public);

    // The list and the policy; a missing policy means "may not".
    let mine = directory::MyWorkspaces {
        workspaces: vec![made.clone()],
        policy: Some(directory::Policy {
            workspace_creation: directory::WorkspaceCreation::Admins.into(),
            may_create_workspaces: false,
        }),
    };
    assert_eq!(
        result(
            &Command::FetchMyWorkspaces,
            ok(directory::MY_WORKSPACES_TYPE, mine.encode_to_vec())
        ),
        Ok(Reply::MyWorkspaces {
            workspaces: vec![w.clone()],
            policy: WorkspacePolicy {
                admins_only: true,
                may_create: false
            },
        })
    );
    let Ok(Reply::MyWorkspaces { policy, .. }) = result(
        &Command::FetchMyWorkspaces,
        ok(
            directory::MY_WORKSPACES_TYPE,
            directory::MyWorkspaces::default().encode_to_vec(),
        ),
    ) else {
        panic!("a list")
    };
    assert!(!policy.may_create);

    // Another type, or a refusal, isn't a workspace.
    assert!(result(&create, ok(directory::MY_WORKSPACES_TYPE, Vec::new())).is_err());
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: directory::ADMINS_ONLY.into(),
        ..Error::default()
    }));
    assert_eq!(result(&create, refused), forbidden(directory::ADMINS_ONLY));

    // Another device's creation is pushed.
    let push = directory::WorkspaceCreated {
        workspace: Some(made),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(directory::WORKSPACE_CREATED, &push),
        Some(Push::WorkspaceCreated(w))
    );
    assert_eq!(pushed(directory::WORKSPACE_CREATED, b"\xff"), None);

    // On the wire, as the gateway expects.
    let Some(Body::Command(c)) = wire(5, None, &create).body else {
        panic!("a command")
    };
    assert_eq!(c.r#type, directory::CREATE_WORKSPACE);
    let asked = directory::CreateWorkspace::decode(c.payload.as_slice()).unwrap();
    assert_eq!(
        (asked.name.as_str(), asked.kind()),
        ("Book club", directory::Kind::Community)
    );
}

/// Slice 4.2: invites in and out of the wire.
#[test]
fn invites_are_read_from_the_wire() {
    use kizuna_contract_directory as directory;

    use kizuna_client_core::backend::Invite;
    let space = [7u8; 16];
    let ada = [9u8; 16];
    let wire_invite = directory::Invite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: space.to_vec(),
        created_by: ada.to_vec(),
        created_by_name: "Ada".into(),
        uses: 2,
        max_uses: 0,
        expires_at_ms: 0,
        created_at_ms: 40,
        revoked_at_ms: 0,
    };
    let want = Invite {
        code: "8XK2PQ7M4D9R".into(),
        workspace_id: Id::from_bytes(space),
        created_by: Id::from_bytes(ada),
        created_by_name: "Ada".into(),
        uses: 2,
        max_uses: None,
        expires_at_ms: None,
        created_at_ms: 40,
        revoked: false,
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let create = Command::CreateInvite {
        workspace: want.workspace_id,
        expires_in_s: 604_800,
        max_uses: 25,
    };
    assert_eq!(
        result(
            &create,
            ok(directory::INVITE_TYPE, wire_invite.encode_to_vec())
        ),
        Ok(Reply::Invite(want.clone()))
    );
    // Zero means "no limit" and "never"; a revoked time means revoked.
    let revoked = directory::Invite {
        max_uses: 5,
        expires_at_ms: 99,
        revoked_at_ms: 50,
        ..wire_invite.clone()
    };
    let revoke = Command::RevokeInvite {
        workspace: want.workspace_id,
        code: want.code.clone(),
    };
    let Ok(Reply::Invite(r)) = result(&revoke, ok(directory::INVITE_TYPE, revoked.encode_to_vec()))
    else {
        panic!("the invite")
    };
    assert_eq!(
        (r.max_uses, r.expires_at_ms, r.revoked),
        (Some(5), Some(99), true)
    );
    assert_eq!(r.uses_label(), "2 / 5");

    let list = directory::Invites {
        invites: vec![wire_invite.clone()],
    };
    let fetch = Command::FetchInvites {
        workspace: want.workspace_id,
    };
    assert_eq!(
        result(&fetch, ok(directory::INVITES_TYPE, list.encode_to_vec())),
        Ok(Reply::Invites(vec![want.clone()]))
    );
    // Not a UUID: the answer isn't understood (never an item left out).
    let broken = directory::Invites {
        invites: vec![
            wire_invite,
            directory::Invite {
                workspace_id: vec![1],
                ..directory::Invite::default()
            },
        ],
    };
    assert_eq!(
        result(&fetch, ok(directory::INVITES_TYPE, broken.encode_to_vec())),
        Err(BackendError::NotUnderstood)
    );
    assert!(result(&fetch, ok(directory::INVITE_TYPE, Vec::new())).is_err());

    // Accepting answers with the workspace; another device hears it.
    let joined = directory::Workspace {
        id: space.to_vec(),
        slug: "garden".into(),
        name: "Garden".into(),
        kind: directory::Kind::Team.into(),
        owner_id: ada.to_vec(),
        member_count: 5,
        me: Some(directory::Membership { joined_at_ms: 77 }),
        ..directory::Workspace::default()
    };
    let accept = Command::AcceptInvite {
        code: "8XK2-PQ7M-4D9R".into(),
    };
    let Ok(Reply::Joined(w)) = result(
        &accept,
        ok(directory::WORKSPACE_TYPE, joined.encode_to_vec()),
    ) else {
        panic!("joined")
    };
    assert_eq!(
        (w.name.as_str(), w.member_count, w.joined_at_ms),
        ("Garden", 5, 77)
    );
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: directory::BANNED.into(),
        ..Error::default()
    }));
    assert_eq!(result(&accept, refused), forbidden(directory::BANNED));
    let push = directory::MemberJoined {
        workspace: Some(joined),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(directory::MEMBER_JOINED, &push),
        Some(Push::WorkspaceJoined(w))
    );

    // On the wire, as the gateway expects.
    let Some(Body::Command(c)) = wire(6, None, &create).body else {
        panic!("a command")
    };
    assert_eq!(c.r#type, directory::CREATE_INVITE);
    let asked = directory::CreateInvite::decode(c.payload.as_slice()).unwrap();
    assert_eq!(
        (asked.workspace_id, asked.expires_in_s, asked.max_uses),
        (space.to_vec(), 604_800, 25)
    );
    let Some(Body::Command(c)) = wire(7, None, &accept).body else {
        panic!("a command")
    };
    assert_eq!(c.r#type, directory::ACCEPT_INVITE);
    assert_eq!(
        directory::AcceptInvite::decode(c.payload.as_slice())
            .unwrap()
            .code,
        "8XK2-PQ7M-4D9R"
    );
}

/// Slice 5.1: channels and categories in and out of the wire.
#[test]
fn channels_are_read_from_the_wire() {
    use kizuna_contract_conversation as conversation;

    let space = [7u8; 16];
    let (info, text) = ([1u8; 16], [2u8; 16]);
    let (rules, general, loose) = ([3u8; 16], [4u8; 16], [5u8; 16]);
    let ada = [9u8; 16];
    let wire_category = |cid: [u8; 16], name: &str, position: i32| conversation::Category {
        id: cid.to_vec(),
        workspace_id: space.to_vec(),
        name: name.into(),
        position,
    };
    let wire_channel =
        |cid: [u8; 16], category: &[u8], name: &str, position: i32| conversation::Channel {
            id: cid.to_vec(),
            workspace_id: space.to_vec(),
            kind: conversation::ChannelKind::Text.into(),
            category_id: category.to_vec(),
            name: name.into(),
            topic: String::new(),
            position,
            member_count: 3,
            is_private: false,
            created_by: ada.to_vec(),
            created_at_ms: 40,
            can_post: true,
            can_mention_everyone: false,
            ..Default::default()
        };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    // Out of order on purpose: the app keeps the sidebar's order.
    let list = conversation::Channels {
        workspace_id: space.to_vec(),
        categories: vec![
            wire_category(text, "Text channels", 1),
            wire_category(info, "Information", 0),
        ],
        channels: vec![
            wire_channel(general, &text, "general", 0),
            conversation::Channel {
                can_post: false,
                ..wire_channel(rules, &info, "rules", 0)
            },
            // No category, no creator: listed first, still kept.
            conversation::Channel {
                created_by: Vec::new(),
                kind: conversation::ChannelKind::Unspecified.into(),
                ..wire_channel(loose, &[], "loose", 0)
            },
        ],
        channel_list: conversation::ChannelList::All.into(),
        may_create_channels: false,
        may_create_categories: true,
    };
    let fetch = Command::FetchChannels {
        workspace: id(&space),
    };
    // Not a UUID: the answer isn't understood (never a channel left out).
    let mut broken = list.clone();
    broken.channels.push(conversation::Channel {
        id: vec![1],
        ..wire_channel(loose, &[], "broken", 0)
    });
    assert_eq!(
        result(
            &fetch,
            ok(conversation::CHANNELS_TYPE, broken.encode_to_vec())
        ),
        Err(BackendError::NotUnderstood)
    );
    let Ok(Reply::Channels(got)) = result(
        &fetch,
        ok(conversation::CHANNELS_TYPE, list.encode_to_vec()),
    ) else {
        panic!("the channels")
    };
    assert_eq!(got.workspace_id, id(&space));
    assert_eq!(got.channel_list, ChannelList::All);
    assert!(!got.may_create_channels && got.may_create_categories);
    let cats: Vec<&str> = got.categories.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cats, ["Information", "Text channels"]);
    let names: Vec<&str> = got.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["loose", "rules", "general"]);
    let loose_one = &got.channels[0];
    assert_eq!(
        (
            &loose_one.category_id,
            &loose_one.created_by,
            loose_one.kind
        ),
        (&None, &None, ChannelKind::Text)
    );
    let rules_one = got.channel_named("rules").unwrap();
    assert_eq!(rules_one.category_id, Some(id(&info)));
    assert_eq!(rules_one.created_by, Some(id(&ada)));
    assert!(!rules_one.can_post);
    assert_eq!((rules_one.member_count, rules_one.created_at_ms), (3, 40));
    // A team's list, unspecified: joined.
    let Ok(Reply::Channels(team)) = result(
        &fetch,
        ok(
            conversation::CHANNELS_TYPE,
            conversation::Channels {
                workspace_id: space.to_vec(),
                ..conversation::Channels::default()
            }
            .encode_to_vec(),
        ),
    ) else {
        panic!("the channels")
    };
    assert_eq!(team.channel_list, ChannelList::Joined);
    assert!(result(&fetch, ok(conversation::CHANNEL_TYPE, Vec::new())).is_err());
    assert!(
        result(
            &fetch,
            ok(
                conversation::CHANNELS_TYPE,
                conversation::Channels::default().encode_to_vec()
            )
        )
        .is_err(),
        "no workspace"
    );

    // Created: the reply, and the push to everyone else.
    let create = Command::CreateChannel {
        workspace: id(&space),
        name: "plan-2027".into(),
        kind: ChannelKind::Text,
        category: Some(id(&text)),
        private: false,
        topic: "Next year".into(),
    };
    let made = conversation::Channel {
        topic: "Next year".into(),
        ..wire_channel([6u8; 16], &text, "plan-2027", 1)
    };
    let Ok(Reply::ChannelCreated(c)) = result(
        &create,
        ok(conversation::CHANNEL_TYPE, made.encode_to_vec()),
    ) else {
        panic!("the channel")
    };
    assert_eq!(
        (c.name.as_str(), c.topic.as_str(), c.position, c.category_id),
        ("plan-2027", "Next year", 1, Some(id(&text)))
    );
    assert!(result(&create, ok(conversation::CATEGORY_TYPE, Vec::new())).is_err());
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: conversation::NO_CHANNELS.into(),
        ..Error::default()
    }));
    assert_eq!(
        result(&create, refused),
        forbidden(conversation::NO_CHANNELS)
    );
    let push = conversation::ChannelCreated {
        channel: Some(made),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(conversation::CHANNEL_CREATED, &push),
        Some(Push::ChannelCreated(c))
    );
    assert_eq!(pushed(conversation::CHANNEL_CREATED, b"\xff"), None);
    assert_eq!(
        pushed(
            conversation::CHANNEL_CREATED,
            &conversation::ChannelCreated::default().encode_to_vec()
        ),
        None,
        "no channel"
    );

    let new_category = Command::CreateCategory {
        workspace: id(&space),
        name: "Projects".into(),
    };
    let projects = wire_category([8u8; 16], "Projects", 2);
    let Ok(Reply::CategoryCreated(p)) = result(
        &new_category,
        ok(conversation::CATEGORY_TYPE, projects.encode_to_vec()),
    ) else {
        panic!("the category")
    };
    assert_eq!(
        p,
        Category {
            id: id(&[8u8; 16]),
            workspace_id: id(&space),
            name: "Projects".into(),
            position: 2,
        }
    );
    let push = conversation::CategoryCreated {
        category: Some(projects),
    }
    .encode_to_vec();
    assert_eq!(
        pushed(conversation::CATEGORY_CREATED, &push),
        Some(Push::CategoryCreated(p))
    );

    // On the wire, as the gateway expects.
    let Some(Body::Command(cmd)) = wire(8, None, &fetch).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, conversation::FETCH_CHANNELS);
    assert_eq!(
        conversation::FetchChannels::decode(cmd.payload.as_slice())
            .unwrap()
            .workspace_id,
        space.to_vec()
    );
    let Some(Body::Command(cmd)) = wire(9, None, &create).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, conversation::CREATE_CHANNEL);
    let asked = conversation::CreateChannel::decode(cmd.payload.as_slice()).unwrap();
    assert_eq!(
        asked,
        conversation::CreateChannel {
            workspace_id: space.to_vec(),
            name: "plan-2027".into(),
            kind: conversation::ChannelKind::Text.into(),
            category_id: text.to_vec(),
            private: false,
            topic: "Next year".into(),
            member_ids: Vec::new(),
        }
    );
    // No category: empty bytes.
    let loose_create = Command::CreateChannel {
        workspace: id(&space),
        name: "ideas".into(),
        kind: ChannelKind::Forum,
        category: None,
        private: true,
        topic: String::new(),
    };
    let Some(Body::Command(cmd)) = wire(10, None, &loose_create).body else {
        panic!("a command")
    };
    let asked = conversation::CreateChannel::decode(cmd.payload.as_slice()).unwrap();
    assert!(asked.category_id.is_empty() && asked.private);
    assert_eq!(asked.kind(), conversation::ChannelKind::Forum);
    let Some(Body::Command(cmd)) = wire(11, None, &new_category).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, conversation::CREATE_CATEGORY);
    let asked = conversation::CreateCategory::decode(cmd.payload.as_slice()).unwrap();
    assert_eq!(
        (asked.workspace_id, asked.name.as_str()),
        (space.to_vec(), "Projects")
    );
}

#[test]
fn messages_are_read_from_the_wire() {
    use kizuna_contract_messaging as messaging;

    let (space, general, other) = ([7u8; 16], [4u8; 16], [5u8; 16]);
    let (ada, message) = ([9u8; 16], [3u8; 16]);
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };

    // Subscribing: the channels go as bytes; the answer keeps the order.
    let subscribe = Command::SubscribeChannels {
        channels: vec![id(&general), id(&other)],
    };
    let Some(Body::Command(cmd)) = wire(1, None, &subscribe).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, messaging::SUBSCRIBE_CHANNELS);
    assert_eq!(
        messaging::SubscribeChannels::decode(cmd.payload.as_slice())
            .unwrap()
            .channel_ids,
        [general.to_vec(), other.to_vec()]
    );
    let done = messaging::Subscribed {
        channel_ids: vec![general.to_vec()],
        refused: vec![other.to_vec()],
    };
    assert_eq!(
        result(
            &subscribe,
            ok(messaging::SUBSCRIBED_TYPE, done.encode_to_vec())
        ),
        Ok(Reply::Subscribed {
            channels: vec![id(&general)],
            refused: vec![id(&other)],
        })
    );
    let broken = messaging::Subscribed {
        channel_ids: vec![general.to_vec(), vec![1]],
        ..done
    };
    assert_eq!(
        result(
            &subscribe,
            ok(messaging::SUBSCRIBED_TYPE, broken.encode_to_vec())
        ),
        Err(BackendError::NotUnderstood),
        "a malformed id is never skipped"
    );
    assert!(result(&subscribe, ok(messaging::MESSAGE_SENT_TYPE, Vec::new())).is_err());

    // Sending: the body, as typed (the server trims it too).
    let send = Command::SendMessage {
        channel: id(&general),
        text: "hello\nthere".into(),
    };
    let Some(Body::Command(cmd)) = wire(2, Some(vec![1, 2]), &send).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, messaging::SEND_MESSAGE);
    assert_eq!(cmd.idempotency_key, [1, 2]);
    assert_eq!(
        messaging::SendMessage::decode(cmd.payload.as_slice()).unwrap(),
        messaging::SendMessage {
            channel_id: general.to_vec(),
            body: Some(messaging::Body {
                text: "hello\nthere".into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: Vec::new(),
            also_to_channel: false,
            new_post: None,
        }
    );
    let sent = messaging::MessageSent {
        id: message.to_vec(),
        seq: 42,
        created_at_ms: 1_700,
        channel_id: Vec::new(),
        ..messaging::MessageSent::default()
    };
    assert_eq!(
        result(
            &send,
            ok(messaging::MESSAGE_SENT_TYPE, sent.encode_to_vec())
        ),
        Ok(Reply::MessageSent {
            id: id(&message),
            seq: 42,
            created_at_ms: 1_700,
        })
    );
    assert!(
        result(
            &send,
            ok(
                messaging::MESSAGE_SENT_TYPE,
                messaging::MessageSent::default().encode_to_vec()
            )
        )
        .is_err(),
        "no id"
    );
    let refused = Some(reply::Result::Error(Error {
        code: ErrorCode::Forbidden.into(),
        message: messaging::CANNOT_POST.into(),
        ..Error::default()
    }));
    assert_eq!(result(&send, refused), forbidden(messaging::CANNOT_POST));

    // Posted: a person's text, and a system message.
    let posted = |m: messaging::ChatMessage| {
        pushed(
            messaging::MESSAGE_POSTED,
            &messaging::MessagePosted {
                message: Some(m),
                quoted: None,
            }
            .encode_to_vec(),
        )
    };
    let wire_message = messaging::ChatMessage {
        channel_id: general.to_vec(),
        id: message.to_vec(),
        seq: 42,
        author_id: ada.to_vec(),
        kind: messaging::MessageKind::Default.into(),
        body: Some(messaging::Body {
            text: "hi".into(),
            rich: None,
        }),
        system: None,
        created_at_ms: 1_700,
        unreadable: false,
        ..messaging::ChatMessage::default()
    };
    assert_eq!(
        posted(wire_message.clone()),
        Some(Push::MessagePosted(ChatMessage {
            channel_id: id(&general),
            id: id(&message),
            seq: 42,
            author_id: id(&ada),
            kind: MessageKind::Text("hi".into()),
            created_at_ms: 1_700,
        }))
    );
    let joined = messaging::ChatMessage {
        kind: messaging::MessageKind::System.into(),
        body: None,
        system: Some(messaging::SystemEvent {
            event: Some(messaging::system_event::Event::Joined(messaging::Joined {})),
        }),
        ..wire_message.clone()
    };
    assert!(matches!(
        posted(joined),
        Some(Push::MessagePosted(ChatMessage {
            kind: MessageKind::Joined,
            ..
        }))
    ));
    // What this build can't show is skipped.
    for unknown in [
        messaging::ChatMessage {
            kind: messaging::MessageKind::Unspecified.into(),
            ..wire_message.clone()
        },
        messaging::ChatMessage {
            body: None,
            ..wire_message.clone()
        },
        messaging::ChatMessage {
            kind: messaging::MessageKind::System.into(),
            system: Some(messaging::SystemEvent::default()),
            ..wire_message.clone()
        },
        messaging::ChatMessage {
            author_id: Vec::new(),
            ..wire_message
        },
    ] {
        assert_eq!(posted(unknown), None);
    }
    assert_eq!(pushed(messaging::MESSAGE_POSTED, b"\xff"), None);

    // A channel moved on.
    let head = messaging::ChannelHeadAdvanced {
        workspace_id: space.to_vec(),
        channel_id: general.to_vec(),
        last_seq: 43,
        last_message_seq: 42,
        last_message_id: message.to_vec(),
        last_message_at_ms: 1_700,
        pin_count: 0,
    };
    assert_eq!(
        pushed(messaging::CHANNEL_HEAD_ADVANCED, &head.encode_to_vec()),
        Some(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: Some(id(&space)),
            channel_id: id(&general),
            last_seq: 43,
            last_message_seq: 42,
            last_message_id: Some(id(&message)),
            last_message_at_ms: 1_700,
        }))
    );
    // A DM's (or group DM's) head: no workspace, empty on the wire.
    let dm = messaging::ChannelHeadAdvanced {
        workspace_id: Vec::new(),
        ..head
    };
    assert_eq!(
        pushed(messaging::CHANNEL_HEAD_ADVANCED, &dm.encode_to_vec()),
        Some(Push::ChannelHeadAdvanced(ChannelHead {
            workspace_id: None,
            channel_id: id(&general),
            last_seq: 43,
            last_message_seq: 42,
            last_message_id: Some(id(&message)),
            last_message_at_ms: 1_700,
        }))
    );
}

#[test]
fn history_is_asked_for_and_read_from_the_wire() {
    use kizuna_contract_messaging as messaging;
    use messaging::fetch_history::Anchor;

    let (general, message, ada) = ([1u8; 16], [3u8; 16], [9u8; 16]);
    // Every anchor, as the server reads it.
    for (anchor, wire_anchor) in [
        (HistoryAnchor::Latest, Anchor::Latest(messaging::Latest {})),
        (HistoryAnchor::Before(40), Anchor::BeforeSeq(40)),
        (HistoryAnchor::After(41), Anchor::AfterSeq(41)),
        (HistoryAnchor::AroundSeq(42), Anchor::AroundSeq(42)),
        (
            HistoryAnchor::AroundId(id(&message)),
            Anchor::AroundId(message.to_vec()),
        ),
    ] {
        let fetch = Command::FetchHistory {
            channel: id(&general),
            anchor,
            limit: 50,
        };
        let Some(Body::Command(cmd)) = wire(4, None, &fetch).body else {
            panic!("a command")
        };
        assert_eq!(cmd.r#type, messaging::FETCH_HISTORY);
        assert_eq!(
            messaging::FetchHistory::decode(cmd.payload.as_slice()).unwrap(),
            messaging::FetchHistory {
                channel_id: general.to_vec(),
                anchor: Some(wire_anchor),
                limit: 50,
            }
        );
    }

    // A page: a message, one whose key is gone, and one this build can't
    // show (skipped).
    let fetch = Command::FetchHistory {
        channel: id(&general),
        anchor: HistoryAnchor::Latest,
        limit: 0,
    };
    let said = messaging::ChatMessage {
        channel_id: general.to_vec(),
        id: message.to_vec(),
        seq: 7,
        author_id: ada.to_vec(),
        kind: messaging::MessageKind::Default.into(),
        body: Some(messaging::Body {
            text: "hi".into(),
            rich: None,
        }),
        system: None,
        created_at_ms: 1_700,
        unreadable: false,
        ..messaging::ChatMessage::default()
    };
    let page = messaging::History {
        messages: vec![
            said.clone(),
            messaging::ChatMessage {
                seq: 8,
                body: None,
                unreadable: true,
                ..said.clone()
            },
            messaging::ChatMessage {
                seq: 9,
                kind: messaging::MessageKind::Unspecified.into(),
                ..said
            },
        ],
        more_before: true,
        more_after: false,
        last_seq: 9,
        quoted: Vec::new(),
        threads: Vec::new(),
    };
    let ok = |type_url: &str, value: Vec<u8>| {
        Some(reply::Result::Ok(Any {
            type_url: type_url.into(),
            value,
        }))
    };
    let message_at = |seq: u64, kind: MessageKind| ChatMessage {
        channel_id: id(&general),
        id: id(&message),
        seq,
        author_id: id(&ada),
        kind,
        created_at_ms: 1_700,
    };
    assert_eq!(
        result(&fetch, ok(messaging::HISTORY_TYPE, page.encode_to_vec())),
        Ok(Reply::History(History {
            messages: vec![
                message_at(7, MessageKind::Text("hi".into())),
                message_at(8, MessageKind::Unreadable),
            ],
            more_before: true,
            more_after: false,
            last_seq: 9,
        }))
    );
    assert!(result(&fetch, ok(messaging::SUBSCRIBED_TYPE, Vec::new())).is_err());
}

#[test]
fn profiles_are_read_from_the_wire() {
    use kizuna_contract_identity::profiles;

    let (ada, mei) = ([9u8; 16], [8u8; 16]);
    let fetch = Command::FetchProfiles {
        ids: vec![id(&ada), id(&mei)],
    };
    let Some(Body::Command(cmd)) = wire(3, None, &fetch).body else {
        panic!("a command")
    };
    assert_eq!(cmd.r#type, profiles::FETCH_PROFILES);
    assert_eq!(
        profiles::FetchProfiles::decode(cmd.payload.as_slice())
            .unwrap()
            .principal_ids,
        [ada.to_vec(), mei.to_vec()]
    );
    let answer = profiles::Profiles {
        profiles: vec![
            profiles::Profile {
                principal_id: ada.to_vec(),
                username: "ada".into(),
                display_name: "Ada Okafor".into(),
                ..profiles::Profile::default()
            },
            // Not visible (or gone): left out by the server.
        ],
    };
    assert_eq!(
        result(
            &fetch,
            Some(reply::Result::Ok(Any {
                type_url: profiles::PROFILES_TYPE.into(),
                value: answer.encode_to_vec(),
            }))
        ),
        Ok(Reply::Profiles(vec![Profile {
            id: id(&ada),
            username: "ada".into(),
            display_name: "Ada Okafor".into(),
        }]))
    );
}

#[test]
fn people_are_called_by_their_display_name_then_username() {
    let p = |username: &str, display_name: &str| Profile {
        id: Id::from_bytes([9u8; 16]),
        username: username.into(),
        display_name: display_name.into(),
    };
    assert_eq!(p("ada", "Ada Okafor").name(), "Ada Okafor");
    assert_eq!(p("ada", "  ").name(), "@ada");
    assert_eq!(p("", "").name(), "Someone");
}
