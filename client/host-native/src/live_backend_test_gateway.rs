//! The scripted gateway the live backend's tests play the server with:
//! a listener that hands each connection to the test, and reading and
//! writing frames on it.

use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_contract_envelope::v1::reply;
use kizuna_contract_envelope::{Any, Body, Reply as WireReply, Welcome, decode, encode, frame};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use super::*;
use crate::clock::at_now;
use kizuna_client_protocol::connection::PING_BIT;

pub(super) type Server = WebSocketStream<TcpStream>;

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

pub(super) async fn next_tcp(conns: &mut mpsc::UnboundedReceiver<TcpStream>) -> TcpStream {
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
pub(super) async fn read_command(ws: &mut Server) -> kizuna_contract_envelope::Command {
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
        replay_last_seq: 0,
        presence_kept: false,
    })
}

/// Reads Hello, answers Welcome.
pub(super) async fn admit(ws: &mut Server, heartbeat_ms: u32) {
    assert!(matches!(read(ws).await, Body::Hello(_)));
    write(ws, welcome(heartbeat_ms)).await;
}

pub(super) fn ok(req_id: u64) -> Body {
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
