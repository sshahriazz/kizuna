//! What the server tells the connection to do (`Control.Reconnect`,
//! `UpdateRequired`, `SignedOut`), and a new session from the app.

use kizuna_client_core::backend::SignedOutReason;
use kizuna_contract_envelope::{
    RateLimited, Reconnect, Resync, SignedOut, SignedOutReason as WireReason, UpdateRequired,
};

use super::*;

fn reconnect(after_ms: u32) -> Body {
    control(control::Action::Reconnect(Reconnect { after_ms }))
}

fn update_required() -> Body {
    control(control::Action::UpdateRequired(UpdateRequired {
        min_client_version: "9.0.0".to_owned(),
        release_url: "https://example.test/r".to_owned(),
        protocol: 0,
    }))
}

fn signed_out(reason: WireReason) -> Body {
    control(control::Action::SignedOut(SignedOut {
        reason: reason.into(),
    }))
}

/// The session token the next `Hello` carries.
fn hello_token(rig: &mut Rig) -> Vec<u8> {
    match written(&rig.up()).as_slice() {
        [Body::Hello(hello)] => hello.session_token.clone(),
        other => panic!("hello, saw {other:?}"),
    }
}

#[test]
fn a_draining_server_is_left_and_come_back_to_within_after_ms() {
    let retry_at = |seed| {
        let mut rig = Rig::with(None, seed);
        let socket = rig.socket;
        rig.admit();
        rig.set(1_000);
        let told = rig.say(reconnect(5_000));
        assert_eq!(told.first(), Some(&Output::Close(socket)), "with a goodbye");
        let (attempt, retry_at) = reconnecting(&told);
        assert_eq!(attempt, 1);
        assert!(retry_at <= at(6_000), "within after_ms");
        assert_eq!(
            rig.at(retry_at.as_millis()),
            [
                Output::Event(Box::new(Event::Status(Status::Connecting))),
                Output::Open(rig.socket)
            ]
        );
        rig.admit();
        retry_at
    };
    assert_eq!(retry_at(5), retry_at(5), "seeded");
    let spread: std::collections::HashSet<_> = (0..8).map(retry_at).collect();
    assert!(
        spread.len() > 1,
        "clients told together don't return together"
    );

    // Before Welcome: the attempt is let go of, the same wait.
    let mut rig = Rig::new();
    rig.up();
    let socket = rig.socket;
    let told = rig.say(reconnect(0));
    assert_eq!(told.first(), Some(&Output::Abandon(socket)));
    assert_eq!(reconnecting(&told), (1, rig.now));
    assert_eq!(rig.conn.next_wake(), Some(rig.now), "at once");
}

#[test]
fn a_build_too_old_stops_until_retry() {
    let mut rig = Rig::new();
    rig.up();
    let socket = rig.socket;
    let told = rig.say(update_required());
    assert_eq!(
        told,
        [
            Output::Abandon(socket),
            Output::Event(Box::new(Event::UpdateRequired {
                min_client_version: "9.0.0".to_owned(),
                release_url: "https://example.test/r".to_owned(),
            })),
            // F-C9: not connected, and not trying.
            Output::Event(Box::new(Event::Status(Status::Suspended))),
        ]
    );
    assert_eq!(rig.conn.next_wake(), None, "no new attempt by itself");
    assert!(rig.at(3_600_000).is_empty());
    assert_eq!(events(&rig.send(1, Command::Ping)), [Event::Queued(1)]);

    rig.conn.retry_now(rig.now);
    assert_eq!(
        rig.take(),
        [
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket),
        ]
    );
    let welcomed = rig.admit();
    assert_eq!(commands(&welcomed).len(), 1, "the outbox goes");

    // Mid-session: a goodbye, then the same stop; a new session also
    // starts it again.
    let socket = rig.socket;
    let told = rig.say(update_required());
    assert_eq!(told.first(), Some(&Output::Close(socket)));
    assert_eq!(
        events(&told).last(),
        Some(&Event::Status(Status::Suspended)),
        "no stale Connected (F-C9)"
    );
    assert_eq!(rig.conn.next_wake(), None);
    rig.conn.set_session(Some("kzs".to_owned()), rig.now);
    assert_eq!(
        rig.take(),
        [
            // Typed signed out, never sent signed in (F-C17).
            Output::Event(Box::new(Event::Reply(
                1,
                Err(kizuna_client_core::backend::Refusal::NotConnected.into())
            ))),
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket),
        ]
    );
    assert_eq!(hello_token(&mut rig), b"kzs");
}

#[test]
fn a_session_the_server_refuses_signs_out_and_reconnects_without_it() {
    let mut rig = Rig::with(Some("kzs_old"), 1);
    assert_eq!(hello_token(&mut rig), b"kzs_old");
    let first = rig.socket;
    let told = rig.say(signed_out(WireReason::Expired));
    assert_ne!(rig.socket, first);
    assert_eq!(
        told,
        [
            Output::Abandon(first),
            Output::Event(Box::new(Event::SignedOut(SignedOutReason::Expired))),
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket),
        ]
    );
    // Straight back, signed out (ping only).
    assert!(hello_token(&mut rig).is_empty());
    rig.say(welcome(HB));

    // Signed in again, then revoked mid-session: the same, with a goodbye.
    rig.conn.set_session(Some("kzs_new".to_owned()), rig.now);
    rig.take();
    assert_eq!(hello_token(&mut rig), b"kzs_new");
    rig.say(welcome(HB));
    let open = rig.socket;
    let told = rig.say(signed_out(WireReason::Revoked));
    assert_eq!(told.first(), Some(&Output::Close(open)));
    assert_eq!(
        events(&told),
        [
            Event::SignedOut(SignedOutReason::Revoked),
            Event::Status(Status::Connecting),
        ]
    );
    assert!(hello_token(&mut rig).is_empty());
}

#[test]
fn a_new_session_reconnects_at_once() {
    // Open: a goodbye, then Connecting and a new socket.
    let mut rig = Rig::with(Some("kzs_first"), 1);
    rig.admit();
    let open = rig.socket;
    rig.conn.set_session(Some("kzs_second".to_owned()), rig.now);
    let out = rig.take();
    assert_eq!(
        out,
        [
            Output::Close(open),
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket),
        ]
    );
    // Opening: let go of, the same.
    let opening = rig.socket;
    rig.conn.set_session(None, rig.now);
    assert_eq!(rig.take().first(), Some(&Output::Abandon(opening)));
    assert!(hello_token(&mut rig).is_empty());

    // Waiting: the wait ends and the backoff starts over (F-C9: another
    // person's attempts aren't this one's).
    assert_eq!(reconnecting(&rig.lose()).0, 1);
    rig.conn.set_session(Some("kzs_third".to_owned()), rig.now);
    assert_eq!(
        rig.take(),
        [
            Output::Event(Box::new(Event::Status(Status::Connecting))),
            Output::Open(rig.socket)
        ]
    );
    assert_eq!(hello_token(&mut rig), b"kzs_third");
    assert_eq!(reconnecting(&rig.lose()).0, 1);
}

/// C11: the server skipped events for this session (its queue was full);
/// the app catches up, and the connection goes on as it was.
#[test]
fn resync_is_passed_on_and_rate_limited_is_not_acted_on_yet() {
    let mut rig = Rig::new();
    rig.admit();
    assert_eq!(
        rig.say(control(control::Action::Resync(Resync::default()))),
        [Output::Event(Box::new(Event::Resync))]
    );
    let limited = control(control::Action::RateLimited(RateLimited::default()));
    assert!(rig.say(limited).is_empty());
    assert!(rig.say(Body::Control(Control { action: None })).is_empty());
    assert_eq!(rig.conn.next_wake(), Some(at(HB.into())), "still open");
}
