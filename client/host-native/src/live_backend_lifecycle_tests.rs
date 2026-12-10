//! Sleep, wake and a new network over a real socket (C5.2): asleep the
//! socket is closed and nothing reconnects; awake it reconnects at once;
//! a network change keeps a connection that answers its ping and replaces
//! one that doesn't, at once.

use std::time::{Duration, Instant};

use futures_util::StreamExt as _;
use kizuna_client_protocol::connection::{CHECK_TIMEOUT, PING_BIT};
use tokio_tungstenite::tungstenite::Message;

use super::test_gateway::{Server, accept, admit, connected, gateway, ok, read, until, write};
use super::*;
use crate::clock::at_now;
use kizuna_client_core::backend::Reply;
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;

/// The heartbeat the server names: no beat comes during a test.
const HB: u32 = 25_000;

/// The server hears the client say goodbye (a close frame, or the end).
async fn said_goodbye(ws: &mut Server) {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("the client closes");
        match message {
            Some(Ok(Message::Close(_)) | Err(_)) | None => return,
            Some(Ok(_)) => {}
        }
    }
}

/// The next command the client sends (heartbeats skipped), its own pings
/// included: (id, key).
async fn next_command(ws: &mut Server) -> (u64, Vec<u8>) {
    loop {
        if let kizuna_contract_envelope::Body::Command(c) = read(ws).await {
            return (c.req_id, c.idempotency_key);
        }
    }
}

/// Generous on a loaded machine: the simulated-clock tests show what is
/// at once; these show it happens over a real socket, well before the
/// slow path (a full backoff, or 2½ heartbeats of silence) could.
const LATE: Duration = Duration::from_secs(15);

/// The client's next connection, within `wait`, upgraded.
async fn accept_within(conns: &mut UnboundedReceiver<TcpStream>, wait: Duration) -> Server {
    let tcp = tokio::time::timeout(wait, conns.recv())
        .await
        .expect("the client connects")
        .unwrap();
    tokio_tungstenite::accept_async(tcp).await.unwrap()
}

/// No new connection comes within `wait`.
async fn no_connection(conns: &mut UnboundedReceiver<TcpStream>, wait: Duration) {
    assert!(
        tokio::time::timeout(wait, conns.recv()).await.is_err(),
        "a connection came"
    );
}

#[tokio::test]
async fn asleep_it_closes_and_waking_reconnects_at_once() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;
    let first = backend.send(Command::Ping, at_now());
    let (sent, key) = next_command(&mut ws).await;
    assert_eq!(sent, first);

    backend.lifecycle(Lifecycle::Suspend, at_now());
    said_goodbye(&mut ws).await;
    until(&mut backend, |e| *e == Event::Status(Status::Suspended)).await;
    // Well past the first backoff steps (250 ms, 500 ms): no attempt.
    no_connection(&mut conns, Duration::from_millis(1_200)).await;
    let second = backend.send(Command::Ping, at_now());
    until(&mut backend, |e| *e == Event::Queued(second)).await;

    // Asleep nothing ever connects (above), so this is the wake's.
    backend.lifecycle(Lifecycle::Resume, at_now());
    let mut ws = accept_within(&mut conns, LATE).await;
    admit(&mut ws, HB).await;
    assert_eq!(next_command(&mut ws).await, (first, key), "the same key");
    assert_eq!(next_command(&mut ws).await.0, second);
    let seen = until(&mut backend, connected).await;
    assert!(
        seen.contains(&Event::Status(Status::Connecting)),
        "{seen:?}"
    );
}

#[tokio::test]
async fn a_new_network_keeps_a_connection_that_answers() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;

    backend.lifecycle(Lifecycle::NetworkChanged, at_now());
    let (ping, key) = next_command(&mut ws).await;
    assert!(ping & PING_BIT != 0 && key.is_empty(), "the check's ping");
    write(&mut ws, ok(ping)).await;
    until(&mut backend, connected).await;

    // Past the check's deadline: still the same connection.
    no_connection(&mut conns, CHECK_TIMEOUT + Duration::from_millis(500)).await;
    let id = backend.send(Command::Ping, at_now());
    assert_eq!(next_command(&mut ws).await.0, id);
    write(&mut ws, ok(id)).await;
    until(&mut backend, |e| *e == Event::Reply(id, Ok(Reply::Pong))).await;
}

#[tokio::test]
async fn a_new_network_replaces_a_silent_connection_at_once() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;
    let id = backend.send(Command::Ping, at_now());
    let (_, key) = next_command(&mut ws).await;

    // The server hears the check's ping and never answers (the socket
    // stays open, as a dead path looks).
    let changed = Instant::now();
    backend.lifecycle(Lifecycle::NetworkChanged, at_now());
    let mut again = accept_within(&mut conns, CHECK_TIMEOUT + LATE).await;
    let took = changed.elapsed();
    // Its deadline is counted in whole milliseconds: a hair early at most.
    assert!(
        took + Duration::from_millis(5) >= CHECK_TIMEOUT,
        "after the check's deadline: {took:?}"
    );
    // Far sooner than the silence limit (2½ heartbeats: over a minute).
    assert!(took < CHECK_TIMEOUT + LATE, "{took:?}");
    admit(&mut again, HB).await;
    assert_eq!(next_command(&mut again).await, (id, key), "sent again");
    let seen = until(&mut backend, connected).await;
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, Event::Status(Status::Reconnecting { .. }))),
        "no backoff: {seen:?}"
    );
    drop(ws);
}
