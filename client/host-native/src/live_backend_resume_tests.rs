//! O1 against a scripted gateway: a signed-in connection that drops comes
//! back with its session's resume token and the newest seq it heard. A
//! resumed session's replay arrives once, then its end, and the command
//! cut off is answered once; a session the server couldn't resume is
//! new, so the next resume counts its seqs from the start. The
//! heartbeat's heads reach the app.

use kizuna_client_core::backend::{Id, Reply, SessionStart};
use kizuna_contract_envelope::{Body, ChannelHead, Heartbeat, Hello};

use super::burst_tests::{ADA, pushed, revoked};
use super::test_gateway::{
    Server, accept, connected, gateway, ok, read, read_command, until, welcome, write,
};
use super::*;
use crate::clock::at_now;

/// The `Hello` that opens `ws`.
pub(super) async fn hello(ws: &mut Server) -> Hello {
    let Body::Hello(hello) = read(ws).await else {
        panic!("hello first")
    };
    hello
}

/// Ada's session welcomed, started as `start` says, with resume token
/// `token` (32 bytes of it).
pub(super) fn signed_in(token: u8, start: SessionStart) -> Body {
    let mut body = welcome(25_000);
    if let Body::Welcome(w) = &mut body {
        w.principal_id = ADA.to_vec();
        w.resume_token = vec![token; 32];
        w.resumed = start == SessionStart::Resumed;
        w.resync = start == SessionStart::Resync;
    }
    body
}

fn reconnecting(e: &Event) -> bool {
    matches!(e, Event::Status(Status::Reconnecting { .. }))
}

/// How each connection in `seen` started, in order.
fn starts(seen: &[Event]) -> Vec<SessionStart> {
    seen.iter()
        .filter_map(|e| match e {
            Event::Welcome(info) => Some(info.start),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_blip_resumes_the_session_and_nothing_comes_twice() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_me".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    let first = hello(&mut ws).await;
    assert!(first.resume_token.is_empty(), "nothing to resume yet");
    assert_eq!(first.last_session_seq, 0);
    write(&mut ws, signed_in(1, SessionStart::New)).await;
    until(&mut backend, connected).await;
    for n in 1..=2 {
        write(&mut ws, revoked(n)).await;
    }
    until(&mut backend, |e| *e == pushed(2)).await;

    // Cut off with a command on its way.
    let id = backend.send(Command::Ping, at_now());
    let sent = read_command(&mut ws).await;
    drop(ws);
    until(&mut backend, reconnecting).await;

    // Back: the session resumes, what was missed is replayed before
    // anything else, and the command cut off goes again with its key.
    let mut ws = accept(&mut conns).await;
    let again = hello(&mut ws).await;
    assert_eq!(again.session_token, b"kzs_me");
    assert_eq!(again.resume_token, vec![1; 32], "the last welcome's token");
    assert_eq!(again.last_session_seq, 2, "the newest seq heard");
    let mut back = signed_in(2, SessionStart::Resumed);
    if let Body::Welcome(w) = &mut back {
        w.replay_last_seq = 3;
    }
    write(&mut ws, back).await;
    write(&mut ws, revoked(3)).await;
    let resent = read_command(&mut ws).await;
    assert_eq!(resent.req_id, id);
    assert_eq!(resent.idempotency_key, sent.idempotency_key, "the same key");
    write(&mut ws, ok(id)).await;
    let seen = until(&mut backend, |e| *e == Event::Reply(id, Ok(Reply::Pong))).await;
    assert_eq!(starts(&seen), [SessionStart::Resumed]);
    let replayed = seen.iter().filter(|e| **e == pushed(3)).count();
    assert_eq!(replayed, 1, "replayed once: {seen:?}");
    let at = |want: &Event| seen.iter().position(|e| e == want);
    let end = at(&Event::Replayed).unwrap_or_else(|| panic!("the replay's end: {seen:?}"));
    assert!(at(&pushed(3)) < Some(end), "after the replay: {seen:?}");
    assert_eq!(seen.iter().filter(|e| **e == Event::Replayed).count(), 1);
    assert!(
        !seen.iter().any(|e| *e == pushed(1) || *e == pushed(2)),
        "nothing heard twice: {seen:?}"
    );

    // Again, but the server couldn't resume it: a new session.
    drop(ws);
    until(&mut backend, reconnecting).await;
    let mut ws = accept(&mut conns).await;
    let third = hello(&mut ws).await;
    assert_eq!(third.resume_token, vec![2; 32], "each resume rotates it");
    assert_eq!(third.last_session_seq, 3);
    write(&mut ws, signed_in(3, SessionStart::Resync)).await;
    let seen = until(&mut backend, connected).await;
    assert_eq!(starts(&seen), [SessionStart::Resync]);

    // The new session's seqs start over.
    drop(ws);
    until(&mut backend, reconnecting).await;
    let mut ws = accept(&mut conns).await;
    let fourth = hello(&mut ws).await;
    assert_eq!(fourth.resume_token, vec![3; 32]);
    assert_eq!(fourth.last_session_seq, 0, "nothing heard in the new one");
}

#[tokio::test]
async fn the_heartbeat_heads_reach_the_app() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_me".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    hello(&mut ws).await;
    write(&mut ws, signed_in(1, SessionStart::New)).await;
    until(&mut backend, connected).await;
    let beat = Heartbeat {
        heads: vec![
            ChannelHead {
                channel_id: 0xc1_u128.to_be_bytes().to_vec(),
                seq: 7,
            },
            ChannelHead {
                channel_id: vec![1, 2, 3],
                seq: 9,
            },
        ],
    };
    write(&mut ws, Body::Heartbeat(beat)).await;
    let heads = Event::Heads(vec![(Id::from_u128(0xc1), 7)]);
    until(&mut backend, |e| *e == heads).await;
}

/// O6 with D13: the socket thread panics, and the restart resumes the
/// session (its token and the newest seq handed over), as after a blip.
#[tokio::test]
async fn a_restart_after_a_panic_resumes_the_session() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_me".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    hello(&mut ws).await;
    write(&mut ws, signed_in(4, SessionStart::New)).await;
    until(&mut backend, connected).await;
    for n in 1..=3 {
        write(&mut ws, revoked(n)).await;
    }
    until(&mut backend, |e| *e == pushed(3)).await;

    backend.panic_thread();
    let mut again = accept(&mut conns).await;
    let resumed = hello(&mut again).await;
    assert_eq!(resumed.session_token, b"kzs_me");
    assert_eq!(resumed.resume_token, vec![4; 32], "handed over");
    assert_eq!(resumed.last_session_seq, 3);
}

/// M2: a restart resumes from one place at most once. Panicking again
/// before any new event (one it can't take, replayed each time) starts a
/// new session, so it doesn't loop on the same event until it gives up.
#[tokio::test]
async fn a_restart_resumes_from_one_place_once() {
    let (base, mut conns) = gateway().await;
    let mut backend = LiveBackend::start_with(&base, "1.2.3", Some("kzs_me".to_owned())).unwrap();
    let mut ws = accept(&mut conns).await;
    hello(&mut ws).await;
    write(&mut ws, signed_in(4, SessionStart::New)).await;
    until(&mut backend, connected).await;
    write(&mut ws, revoked(1)).await;
    until(&mut backend, |e| *e == pushed(1)).await;

    backend.panic_thread();
    let mut again = accept(&mut conns).await;
    let first = hello(&mut again).await;
    assert_eq!(first.resume_token, vec![4; 32]);
    assert_eq!(first.last_session_seq, 1);

    // It panics again, nothing new seen: a new session, not the same replay.
    backend.panic_thread();
    let mut third = accept(&mut conns).await;
    let fresh = hello(&mut third).await;
    assert!(
        fresh.resume_token.is_empty(),
        "not resumed from there twice"
    );
    assert_eq!(fresh.session_token, b"kzs_me");
}
