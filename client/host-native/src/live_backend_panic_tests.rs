//! A panic on the socket thread (O6) over a real socket: the thread
//! restarts with a new connection that delivers what is sent after;
//! commands on their way or sent meanwhile go once, with their keys;
//! rapid panics stop at the bound (`Failed`: "Can't connect") until Retry; a restart resumes the session.

use std::time::Duration;

use futures_util::StreamExt as _;
use kizuna_client_core::backend::Reply;
use kizuna_contract_envelope::{Body, decode};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_tungstenite::tungstenite::Message;

use super::test_gateway::{
    Server, accept, admit, connected, gateway, next_tcp, ok, read_command, until, welcome, write,
};
use super::*;
use crate::clock::at_now;

/// The heartbeat the server names: no beat comes during a test.
const HB: u32 = 25_000;

fn status(e: &Event, want: Status) -> bool {
    *e == Event::Status(want)
}

fn replies(seen: &[Event], id: CommandId) -> usize {
    seen.iter()
        .filter(|e| matches!(e, Event::Reply(answered, _) if *answered == id))
        .count()
}

/// The next connection that says `Hello`, welcomed: the sockets the
/// panicked drivers let go of while opening end first.
async fn next_admitted(conns: &mut UnboundedReceiver<TcpStream>) -> Server {
    loop {
        let Ok(mut ws) = tokio_tungstenite::accept_async(next_tcp(conns).await).await else {
            continue;
        };
        let first = tokio::time::timeout(Duration::from_secs(5), ws.next()).await;
        if let Ok(Some(Ok(Message::Binary(bytes)))) = first
            && matches!(decode(&bytes).map(|f| f.body), Ok(Some(Body::Hello(_))))
        {
            write(&mut ws, welcome(HB)).await;
            return ws;
        }
    }
}

/// No command (the connection's own pings aside) comes within `wait`.
async fn no_command(ws: &mut Server, wait: Duration) {
    let came = tokio::time::timeout(wait, read_command(ws)).await;
    assert!(came.is_err(), "a command came: {came:?}");
}

#[tokio::test]
async fn a_panic_restarts_the_thread_and_a_later_command_goes() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;

    backend.panic_thread();
    let seen = until(&mut backend, |e| status(e, Status::Connecting)).await;
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::Status(Status::Reconnecting { attempt: 1, .. }))),
        "a restart's wait shows first: {seen:?}"
    );
    // The old socket went with its runtime (no goodbye).
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("the old socket ends");
        if matches!(message, None | Some(Err(_))) {
            break;
        }
    }

    let mut again = accept(&mut conns).await;
    admit(&mut again, HB).await;
    until(&mut backend, connected).await;
    let id = backend.send(Command::Ping, at_now());
    assert_eq!(read_command(&mut again).await.req_id, id);
    write(&mut again, ok(id)).await;
    until(&mut backend, |e| *e == Event::Reply(id, Ok(Reply::Pong))).await;
}

#[tokio::test]
async fn commands_on_their_way_or_sent_meanwhile_go_once_with_their_keys() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;
    // Answered before the panic: never sent again.
    let answered = backend.send(Command::Ping, at_now());
    assert_eq!(read_command(&mut ws).await.req_id, answered);
    write(&mut ws, ok(answered)).await;
    until(&mut backend, |e| {
        *e == Event::Reply(answered, Ok(Reply::Pong))
    })
    .await;
    // On its way: the server has it, and its answer never comes.
    let on_way = backend.send(Command::Ping, at_now());
    let first = read_command(&mut ws).await;
    assert_eq!(first.req_id, on_way);

    backend.panic_thread();
    // Sent while the thread restarts: it waits in the channel.
    let meanwhile = backend.send(Command::Ping, at_now());

    let mut again = accept(&mut conns).await;
    admit(&mut again, HB).await;
    let resent = read_command(&mut again).await;
    assert_eq!(resent.req_id, on_way);
    assert_eq!(
        resent.idempotency_key, first.idempotency_key,
        "the same key"
    );
    let next = read_command(&mut again).await;
    assert_eq!(next.req_id, meanwhile);
    assert_eq!(
        next.idempotency_key[..8],
        first.idempotency_key[..8],
        "the same prefix"
    );
    no_command(&mut again, Duration::from_millis(300)).await;

    write(&mut again, ok(on_way)).await;
    write(&mut again, ok(meanwhile)).await;
    let mut seen = until(&mut backend, |e| {
        *e == Event::Reply(meanwhile, Ok(Reply::Pong))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    seen.extend(backend.poll(at_now()));
    assert_eq!(replies(&seen, on_way), 1, "{seen:?}");
    assert_eq!(replies(&seen, meanwhile), 1, "{seen:?}");
    assert_eq!(replies(&seen, answered), 0, "{seen:?}");
}

/// O4 with O6: a send kept from an earlier run of the app goes again
/// after a panic under its earlier key, and so does its Retry.
#[tokio::test]
async fn a_kept_send_keeps_its_earlier_key_through_a_panic() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;
    let earlier = IdempotencyKey([9; 16]);
    let kept = backend.send_keyed(Command::Ping, earlier, at_now());
    assert_eq!(read_command(&mut ws).await.idempotency_key, [9; 16]);

    backend.panic_thread();
    let mut again = accept(&mut conns).await;
    admit(&mut again, HB).await;
    let resent = read_command(&mut again).await;
    assert_eq!((resent.req_id, resent.idempotency_key), (kept, vec![9; 16]));
    write(&mut again, ok(kept)).await;
    until(&mut backend, |e| *e == Event::Reply(kept, Ok(Reply::Pong))).await;

    // Answered, then the thread restarts again: Retry keeps the key.
    backend.panic_thread();
    let mut third = accept(&mut conns).await;
    admit(&mut third, HB).await;
    until(&mut backend, connected).await;
    backend.resend(kept, Command::Ping, at_now());
    let retried = read_command(&mut third).await;
    assert_eq!(
        (retried.req_id, retried.idempotency_key),
        (kept, vec![9; 16])
    );
}

#[tokio::test]
async fn rapid_panics_stop_at_the_bound_until_retry() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_quick(&base).unwrap();
    let mut ws = accept(&mut conns).await;
    admit(&mut ws, HB).await;
    until(&mut backend, connected).await;
    for _ in 0..PANIC_LIMIT {
        backend.panic_thread();
    }
    let seen = until(&mut backend, |e| status(e, Status::Failed)).await;
    let waits: Vec<u32> = seen
        .iter()
        .filter_map(|e| match e {
            Event::Status(Status::Reconnecting { attempt, .. }) => Some(*attempt),
            _ => None,
        })
        .collect();
    let limit = u32::try_from(PANIC_LIMIT).unwrap();
    assert_eq!(waits, (1..limit).collect::<Vec<_>>(), "{seen:?}");

    // Stopped: a command waits, and nothing restarts.
    let waiting = backend.send(Command::Ping, at_now());
    until(&mut backend, |e| *e == Event::Queued(waiting)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let quiet = backend.poll(at_now());
    assert!(
        !quiet.iter().any(|e| matches!(e, Event::Status(_))),
        "stays stopped: {quiet:?}"
    );
    assert_eq!(backend.status(), Status::Failed);

    // Retry starts again, and the waiting command goes.
    backend.retry_now(at_now());
    until(&mut backend, |e| status(e, Status::Connecting)).await;
    let mut ws = next_admitted(&mut conns).await;
    let sent = read_command(&mut ws).await;
    assert_eq!(sent.req_id, waiting);
    write(&mut ws, ok(waiting)).await;
    until(&mut backend, |e| {
        *e == Event::Reply(waiting, Ok(Reply::Pong))
    })
    .await;

    // The count started over: one more panic restarts.
    backend.panic_thread();
    until(&mut backend, |e| {
        matches!(e, Event::Status(Status::Reconnecting { attempt: 1, .. }))
    })
    .await;
}
