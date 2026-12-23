//! The outbox: commands wait while not connected, unanswered ones go
//! again after a drop with their keys, and Retry sends a refused one
//! again under its own id.

use kizuna_client_core::backend::{
    BackendError, Id, MessagingCommand, MessagingReply, Refusal, Reply, SendOptions,
};
use kizuna_contract_envelope::{Error, ErrorCode, Message as _};
use kizuna_contract_messaging as messaging;

use super::*;

fn send_message() -> Command {
    Command::Messaging(MessagingCommand::SendMessage {
        channel: Id::from_bytes([4u8; 16]),
        text: "hello".to_owned(),
        options: SendOptions::default(),
    })
}

#[test]
fn commands_wait_while_connecting_and_go_out_once_connected() {
    let mut rig = Rig::new();
    assert_eq!(events(&rig.send(1, Command::Ping)), [Event::Queued(1)]);
    // Already waiting: left to its first answer.
    assert!(rig.send(1, Command::Ping).is_empty());
    assert_eq!(rig.send(2, send_message()).len(), 1);

    let welcomed = rig.admit();
    let sent = commands(&welcomed);
    assert_eq!(ids(&welcomed), [1, 2]);
    assert_eq!(sent[0].idempotency_key, key(1));
    assert_eq!(sent[1].idempotency_key, key(2));

    // Connected: straight out, not queued.
    let now = rig.send(3, Command::Ping);
    assert_eq!(ids(&now), [3]);
    assert!(events(&now).is_empty());
}

#[test]
fn unanswered_commands_go_again_after_a_drop_with_their_keys() {
    let mut rig = Rig::new();
    rig.admit();
    let first = commands(&rig.send(5, send_message()));
    let lost = rig.lose();
    assert_eq!(reconnecting(&lost).0, 1);
    assert!(written(&lost).is_empty(), "the socket is gone");

    // Waiting: a new one is queued.
    assert_eq!(events(&rig.send(3, Command::Ping)), [Event::Queued(3)]);
    // On its way already (unanswered): not queued twice.
    assert!(rig.send(5, send_message()).is_empty());
    rig.wake();
    let again = rig.admit();
    // In id order: the outbox joins the unanswered.
    assert_eq!(ids(&again), [3, 5]);
    let resent = commands(&again).pop().unwrap();
    assert_eq!(
        resent.idempotency_key, first[0].idempotency_key,
        "the same key"
    );
    assert_eq!(resent.payload, first[0].payload);

    rig.say(ok(3));
    rig.say(ok(5));
    rig.lose();
    rig.wake();
    assert!(ids(&rig.admit()).is_empty(), "answered: not sent again");
}

/// D11: an unanswered command the app's rule doesn't let go again (the
/// server doesn't dedupe it: it may have run) is answered "the connection
/// stopped" on the next connection, before the rest go.
#[test]
fn unanswered_commands_the_rule_refuses_are_answered_not_sent_again() {
    let mut rig = Rig::new();
    rig.conn
        .resend_only(|c| !matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })));
    rig.admit();
    rig.send(5, send_message());
    rig.send(6, Command::Ping);
    rig.lose();
    rig.wake();
    let again = rig.admit();
    assert_eq!(ids(&again), [6], "only what the rule allows");
    assert!(
        events(&again).contains(&Event::Reply(5, Err(Refusal::NotConnected.into()))),
        "{:?}",
        events(&again)
    );
}

/// A command the app's rule doesn't let wait goes now or not at all: sent
/// while there is no connection it is refused at once, and the next
/// connection never sees it.
#[test]
fn a_command_that_may_not_wait_is_refused_while_not_connected() {
    let mut rig = Rig::new();
    let keep = |c: &Command| !matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }));
    rig.conn.queue_only(keep);
    let refused = |id| Event::Reply(id, Err(Refusal::NotConnected.into()));
    assert_eq!(events(&rig.send(1, send_message())), [refused(1)]);
    assert_eq!(ids(&rig.admit()), [] as [u64; 0], "opening: it didn't wait");
    assert_eq!(ids(&rig.send(2, send_message())), [2], "connected: it goes");
    rig.say(ok(2));
    rig.lose();
    assert_eq!(events(&rig.send(3, send_message())), [refused(3)]);
    assert_eq!(events(&rig.send(4, Command::Ping)), [Event::Queued(4)]);
    rig.wake();
    assert_eq!(ids(&rig.admit()), [4], "only what may wait");
}

/// Slice 6.3: Retry sends a refused command again under its id, with the
/// same idempotency key, so a send that did commit is answered with its
/// first result.
#[test]
fn a_refused_send_is_retried_with_its_own_key() {
    let mut rig = Rig::new();
    rig.admit();
    let first = commands(&rig.send(1, send_message())).pop().unwrap();
    rig.send(2, Command::Ping);
    let unavailable = Error {
        code: ErrorCode::Unavailable.into(),
        message: "The server couldn't take it just now.".to_owned(),
        retry_after_ms: 0,
        error_id: "e".to_owned(),
    };
    let refused = rig.say(Body::Reply(WireReply {
        req_id: 1,
        result: Some(reply::Result::Error(unavailable)),
    }));
    assert!(matches!(
        events(&refused).as_slice(),
        [Event::Reply(1, Err(BackendError::Api(_)))]
    ));

    // Retry: the same id, key and request; again while on its way, left
    // to its first answer.
    rig.conn.resend(1, send_message());
    rig.conn.resend(1, send_message());
    rig.conn.send(3, Command::Ping);
    let out = rig.take();
    let [again, after] = commands(&out).try_into().unwrap();
    assert_eq!(again.req_id, 1);
    assert_eq!(again.idempotency_key, first.idempotency_key, "the same key");
    assert_eq!(again.payload, first.payload);
    assert_eq!(after.req_id, 3, "once");

    // The server's stored result (the first did commit).
    let sent = messaging::MessageSent {
        id: [3u8; 16].to_vec(),
        seq: 7,
        created_at_ms: 1_700,
        ..messaging::MessageSent::default()
    };
    let answered = rig.say(Body::Reply(WireReply {
        req_id: 1,
        result: Some(reply::Result::Ok(Any {
            type_url: messaging::MESSAGE_SENT_TYPE.into(),
            value: sent.encode_to_vec(),
        })),
    }));
    assert_eq!(
        events(&answered),
        [Event::Reply(
            1,
            Ok(Reply::Messaging(MessagingReply::MessageSent {
                id: Id::from_bytes([3u8; 16]),
                seq: 7,
                created_at_ms: 1_700,
                channel: Id::from_bytes([4u8; 16]),
                next_post_at_ms: None,
            }))
        )]
    );
}

#[test]
fn writes_to_a_socket_that_broke_are_dropped() {
    let mut rig = Rig::new();
    rig.admit();
    let socket = rig.socket;
    // The host's first write fails with these still to do.
    rig.conn.send(1, Command::Ping);
    rig.conn.send(2, Command::Ping);
    assert!(matches!(rig.conn.poll_output(), Some(Output::Write(..))));
    rig.conn.closed(socket, Closed::Lost, rig.now);
    let rest = rig.take();
    assert!(rest.iter().all(|o| o.socket().is_none()), "{rest:?}");
    assert_eq!(reconnecting(&rest).0, 1);
    // Both go on the next connection.
    rig.wake();
    assert_eq!(ids(&rig.admit()), [1, 2]);
}

/// O4: a send kept from an earlier run goes under that run's key, and
/// again under it after a drop and on Retry; the rest keep this run's.
#[test]
fn a_kept_send_goes_under_its_earlier_key() {
    let mut rig = Rig::new();
    let earlier = kizuna_client_core::backend::IdempotencyKey([9; 16]);
    rig.conn.send_keyed(1, earlier, send_message());
    rig.send(2, Command::Ping);
    let welcomed = rig.admit();
    let sent = commands(&welcomed);
    assert_eq!(ids(&welcomed), [1, 2]);
    assert_eq!(sent[0].idempotency_key, [9; 16], "the earlier run's key");
    assert_eq!(sent[1].idempotency_key, key(2), "this run's");
    assert_eq!(
        crate::connection::idempotency_key(KEY_PREFIX, 2).0.to_vec(),
        key(2)
    );

    rig.lose();
    rig.wake();
    let again = commands(&rig.admit());
    assert_eq!(again[0].idempotency_key, [9; 16], "again after a drop");

    let unavailable = Error {
        code: ErrorCode::Unavailable.into(),
        message: "The server couldn't take it just now.".to_owned(),
        retry_after_ms: 0,
        error_id: "e".to_owned(),
    };
    rig.say(Body::Reply(WireReply {
        req_id: 1,
        result: Some(reply::Result::Error(unavailable)),
    }));
    rig.conn.resend(1, send_message());
    let retried = commands(&rig.take());
    assert_eq!(retried[0].idempotency_key, [9; 16], "Retry keeps it");
}

#[test]
fn after_stop_nothing_is_sent_or_timed() {
    let mut rig = Rig::new();
    rig.admit();
    rig.send(1, Command::Ping);
    let socket = rig.socket;
    rig.conn.stop();
    assert_eq!(rig.take(), [Output::Close(socket)]);
    assert_eq!(rig.conn.next_wake(), None);
    assert_eq!(
        events(&rig.send(2, Command::Ping)),
        [Event::Reply(2, Err(Refusal::NotConnected.into()))]
    );
    assert!(rig.say(ok(1)).is_empty());
    rig.conn.retry_now(rig.now);
    rig.conn.set_session(Some("kzs".to_owned()), rig.now);
    assert!(rig.at(1_000_000).is_empty());

    // Stopped while opening: it stops opening.
    let mut rig = Rig::new();
    let socket = rig.socket;
    rig.conn.stop();
    assert_eq!(rig.take(), [Output::Abandon(socket)]);
}
