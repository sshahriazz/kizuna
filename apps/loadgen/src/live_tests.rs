//! A session's state across a reconnect, without a server: frames are
//! built here as the server would send them.

use std::time::{Duration, Instant};

use kizuna_contract_envelope::{
    Any, Body, Command, Error, ErrorCode, Event, Frame, Reply, decode, frame, v1::reply,
};
use kizuna_contract_messaging as messaging;
use uuid::Uuid;

use super::*;
use crate::ledger::Entry;
use crate::session::Plan;
use crate::shared::Shared;

fn plan(channel: Uuid) -> Plan {
    Plan {
        index: 0,
        principal: Uuid::now_v7(),
        token: String::new(),
        channels: vec![(0, channel)],
    }
}

/// The command in a frame's bytes.
fn command_of(bytes: &[u8]) -> Command {
    match decode(bytes).unwrap().body {
        Some(Body::Command(c)) => c,
        other => panic!("not a command: {other:?}"),
    }
}

fn ok(req_id: u64, seq: u64) -> Frame {
    frame(Body::Reply(Reply {
        req_id,
        result: Some(reply::Result::Ok(Any {
            type_url: messaging::MESSAGE_SENT_TYPE.into(),
            value: messaging::MessageSent {
                seq,
                ..messaging::MessageSent::default()
            }
            .encode_to_vec(),
        })),
    }))
}

fn refused(req_id: u64, code: ErrorCode, retry_after_ms: u32) -> Frame {
    frame(Body::Reply(Reply {
        req_id,
        result: Some(reply::Result::Error(Error {
            code: code.into(),
            retry_after_ms,
            ..Error::default()
        })),
    }))
}

fn message(shared: &Shared, channel: Uuid, seq: u64, n: u64) -> messaging::ChatMessage {
    messaging::ChatMessage {
        channel_id: channel.as_bytes().to_vec(),
        seq,
        body: Some(messaging::Body {
            text: shared.body(n),
            rich: None,
        }),
        ..messaging::ChatMessage::default()
    }
}

fn posted(shared: &Shared, channel: Uuid, seq: u64, n: u64) -> Frame {
    frame(Body::Event(Event {
        r#type: messaging::MESSAGE_POSTED.into(),
        payload: messaging::MessagePosted {
            message: Some(message(shared, channel, seq, n)),
            quoted: None,
        }
        .encode_to_vec(),
        ..Event::default()
    }))
}

fn heard(live: Live<'_>) -> Vec<Entry> {
    live.finish().receipts.remove(0).entries
}

/// Step 4: a send that had no answer when the connection dropped goes
/// again with its key and its payload, byte for byte, under a new req_id;
/// the answer to the resend acknowledges it once.
#[test]
fn unanswered_sends_go_again_with_the_same_key() {
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 4);
    let mut live = Live::new(&plan(channel), &shared, true);
    let first = command_of(&live.send(0, 0, 2).unwrap());
    let answered = command_of(&live.send(1, 0, 2).unwrap());
    assert_eq!(first.idempotency_key.len(), 16);
    assert_ne!(first.idempotency_key, answered.idempotency_key);
    assert_eq!(live.frame(ok(answered.req_id, 8)), Next::Carry);
    live.dropped();

    let again = live.resend();
    assert_eq!(again.len(), 1, "only the unanswered one");
    let again = command_of(&again[0]);
    assert_eq!(again.idempotency_key, first.idempotency_key);
    assert_eq!(again.payload, first.payload);
    assert_eq!(again.r#type, messaging::SEND_MESSAGE);
    assert_ne!(again.req_id, first.req_id);
    assert_eq!(live.recovered.resent, 1);
    // The old req_id is gone: a late answer to it changes nothing.
    live.frame(ok(first.req_id, 7));
    live.frame(ok(again.req_id, 7));
    let out = live.finish();
    assert_eq!(out.unanswered, 0);
    assert_eq!(
        out.acknowledged,
        [
            (0, Entry { seq: 8, message: 1 }),
            (0, Entry { seq: 7, message: 0 })
        ]
    );
    assert_eq!(
        shared.ack.merged().len(),
        1,
        "a resend's reply isn't a latency"
    );
}

/// A retryable refusal (UNAVAILABLE, RATE_LIMITED) waits its turn, then
/// goes again with the same key; any other refusal is an error at once.
#[test]
fn retryable_refusals_go_again_with_the_same_key() {
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 4);
    let mut live = Live::new(&plan(channel), &shared, true);
    let sent = command_of(&live.send(0, 0, 1).unwrap());
    live.frame(refused(sent.req_id, ErrorCode::RateLimited, 1_500));
    let due = live.next_due().unwrap();
    assert!(
        due >= Instant::now() + Duration::from_millis(1_400),
        "retry_after_ms"
    );
    assert!(live.due(Instant::now()).is_empty(), "not yet");
    let again = live.due(due);
    assert_eq!(again.len(), 1);
    let again = command_of(&again[0]);
    assert_eq!(
        (&again.idempotency_key, &again.payload),
        (&sent.idempotency_key, &sent.payload)
    );
    live.frame(refused(again.req_id, ErrorCode::Unavailable, 0));
    let due = live.next_due().unwrap();
    assert!(due <= Instant::now() + backoff::MOST);
    let third = command_of(&live.due(due)[0]);
    assert_eq!(third.idempotency_key, sent.idempotency_key);
    assert_eq!(live.recovered.retried, 2);
    assert_eq!(
        shared.counts().refused,
        0,
        "retryable refusals aren't errors"
    );

    for code in [
        ErrorCode::Forbidden,
        ErrorCode::Invalid,
        ErrorCode::NotFound,
    ] {
        let s = command_of(&live.send(1, 0, 1).unwrap());
        live.frame(refused(s.req_id, code, 0));
    }
    assert_eq!(shared.counts().refused, 3);
    assert!(retryable(ErrorCode::Unavailable) && retryable(ErrorCode::RateLimited));
    assert!(!retryable(ErrorCode::Internal) && !retryable(ErrorCode::Unspecified));

    // `run` counts every refusal, as before.
    let strict_shared = Shared::new("t".into(), 1);
    let mut strict = Live::new(&plan(channel), &strict_shared, false);
    let s = command_of(&strict.send(0, 0, 1).unwrap());
    strict.frame(refused(s.req_id, ErrorCode::Unavailable, 0));
    assert_eq!(strict_shared.counts().refused, 1);
    assert_eq!(strict.next_due(), None);
}

/// Step 3: heard 1–2 live, dropped; back, heard 5 live, then caught up on
/// 3–5 from history. 3 and 4 go in their place, 5 counts once, and the
/// cursor moves past the gap only once caught up.
#[test]
fn catch_up_fills_the_gap_in_place_and_counts_overlap_once() {
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 8);
    for n in 0..5 {
        shared.sending(n, 1);
    }
    let mut live = Live::new(&plan(channel), &shared, true);
    live.frame(posted(&shared, channel, 1, 0));
    live.frame(posted(&shared, channel, 2, 1));
    assert_eq!(live.cursor(0), 2);
    live.dropped();
    live.frame(posted(&shared, channel, 5, 4));
    assert_eq!(live.cursor(0), 2, "behind: a gap may come before 5");

    let page = [
        message(&shared, channel, 3, 2),
        message(&shared, channel, 4, 3),
        message(&shared, channel, 5, 4),
        messaging::ChatMessage {
            seq: 6,
            ..messaging::ChatMessage::default()
        }, // a system message: not this run's
    ];
    live.catch_up(0, &page);
    live.advance(0, 6);
    live.caught_up(0);
    assert_eq!(live.cursor(0), 6);
    // 4 again, live, after catch-up brought it: the overlap, kept once.
    live.frame(posted(&shared, channel, 4, 3));
    assert_eq!(
        live.recovered,
        Recovered {
            caught_up: 2,
            overlaps: 2,
            ..Recovered::default()
        }
    );
    let e = |seq, message| Entry { seq, message };
    assert_eq!(heard(live), [e(1, 0), e(2, 1), e(3, 2), e(4, 3), e(5, 4)]);
    assert_eq!(shared.delivery.merged().len(), 3, "live only");
    assert_eq!(shared.counts().deliveries, 5);
}

/// The same message twice live (not by catch-up) is a duplicate the
/// ledger must see, even across a reconnect.
#[test]
fn a_live_duplicate_stays_a_duplicate() {
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 4);
    let mut live = Live::new(&plan(channel), &shared, true);
    live.frame(posted(&shared, channel, 1, 0));
    live.dropped();
    live.catch_up(0, &[]);
    live.caught_up(0);
    live.frame(posted(&shared, channel, 1, 0));
    let entries = heard(live);
    let v = crate::ledger::verify(
        &[(0, Entry { seq: 1, message: 0 })],
        &[crate::ledger::Receipts {
            channel: 0,
            entries,
            by_seq: false,
        }],
    );
    assert_eq!(v.duplicated, 1);
}

/// Slice 2.4: events carry the session's numbering, which the next
/// `Hello` resumes from; a resumed session's channels follow what they
/// hear at once (the replay has no gap). `Control.Resync` doesn't end
/// the connection: it asks for a resync in place.
#[test]
fn a_resumed_session_follows_on_and_a_resync_is_asked_in_place() {
    use kizuna_contract_envelope::{Control, Resync, v1::control};
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 4);
    let mut live = Live::new(&plan(channel), &shared, true);
    live.resumption.welcomed(false, vec![9; 32]);
    let numbered = |f: Frame, session_seq: u64| {
        let Some(Body::Event(mut e)) = f.body else {
            unreachable!()
        };
        e.session_seq = session_seq;
        frame(Body::Event(e))
    };
    live.frame(numbered(posted(&shared, channel, 1, 0), 1));
    live.frame(numbered(posted(&shared, channel, 2, 1), 2));
    assert_eq!(live.resumption.hello(), Some((vec![9; 32], 2)));

    live.dropped();
    live.resumption.welcomed(true, vec![8; 32]);
    live.resumed();
    live.frame(numbered(posted(&shared, channel, 3, 2), 3));
    assert_eq!(live.cursor(0), 3, "the cursor follows at once");
    assert_eq!(live.recovered.resumed, 1);
    assert_eq!(live.resumption.hello(), Some((vec![8; 32], 3)));

    let resync = frame(Body::Control(Control {
        action: Some(control::Action::Resync(Resync::default())),
    }));
    assert_eq!(live.frame(resync), Next::Carry, "the connection stays");
    assert!(live.resumption.take_resync());
    assert!(!live.resumption.take_resync(), "once");
}

/// Slice 7.2 on the message path: every [`REPLY_EVERY`]th send replies to
/// the session's last acknowledged message in that channel; a reply heard
/// without its original (`MessagePosted.quoted`) is an error.
#[test]
fn every_fourth_send_replies_and_a_reply_must_carry_its_quote() {
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 8);
    let mut live = Live::new(&plan(channel), &shared, true);
    let reply_of = |bytes: &[u8]| {
        messaging::SendMessage::decode(command_of(bytes).payload.as_slice())
            .unwrap()
            .reply_to_id
    };
    let first = command_of(&live.send(0, 0, 2).unwrap());
    let original = vec![7; 16];
    live.frame(frame(Body::Reply(Reply {
        req_id: first.req_id,
        result: Some(reply::Result::Ok(Any {
            type_url: messaging::MESSAGE_SENT_TYPE.into(),
            value: messaging::MessageSent {
                id: original.clone(),
                seq: 1,
                ..messaging::MessageSent::default()
            }
            .encode_to_vec(),
        })),
    })));
    for n in 1..REPLY_EVERY - 1 {
        assert!(reply_of(&live.send(n, 0, 2).unwrap()).is_empty());
    }
    assert_eq!(
        reply_of(&live.send(REPLY_EVERY - 1, 0, 2).unwrap()),
        original
    );

    let reply = |quoted: Option<messaging::ChatMessage>| {
        frame(Body::Event(Event {
            r#type: messaging::MESSAGE_POSTED.into(),
            payload: messaging::MessagePosted {
                message: Some(messaging::ChatMessage {
                    reply_to_id: original.clone(),
                    ..message(&shared, channel, 2, 1)
                }),
                quoted,
            }
            .encode_to_vec(),
            ..Event::default()
        }))
    };
    live.frame(reply(Some(messaging::ChatMessage {
        id: original.clone(),
        ..messaging::ChatMessage::default()
    })));
    assert_eq!(shared.counts().refused, 0, "quoted: fine");
    live.frame(reply(None));
    assert_eq!(shared.counts().refused, 1, "a reply without its quote");
}

/// Slice 7.4 on the message path: every [`MENTION_EVERY`]th send mentions
/// its sender; a mention heard that the server didn't keep is an error.
#[test]
fn every_fifth_send_mentions_its_sender_and_it_must_be_kept() {
    let channel = Uuid::now_v7();
    let shared = Shared::new("t".into(), 8);
    let p = plan(channel);
    let mut live = Live::new(&p, &shared, true);
    let text_of = |bytes: &[u8]| {
        messaging::SendMessage::decode(command_of(bytes).payload.as_slice())
            .unwrap()
            .body
            .unwrap()
            .text
    };
    let token = messaging::mentions::user_token(p.principal.as_bytes());
    for n in 0..MENTION_EVERY - 1 {
        assert_eq!(text_of(&live.send(n, 0, 2).unwrap()), shared.body(n));
    }
    let n = MENTION_EVERY - 1;
    let text = text_of(&live.send(n, 0, 2).unwrap());
    assert_eq!(text, format!("{} {token}", shared.body(n)));
    assert_eq!(shared.message_of(&text), Some(n), "still this run's");

    let heard = |mention_user_ids: Vec<Vec<u8>>| {
        frame(Body::Event(Event {
            r#type: messaging::MESSAGE_POSTED.into(),
            payload: messaging::MessagePosted {
                message: Some(messaging::ChatMessage {
                    body: Some(messaging::Body {
                        text: text.clone(),
                        rich: None,
                    }),
                    mention_user_ids,
                    ..message(&shared, channel, 1, n)
                }),
                quoted: None,
            }
            .encode_to_vec(),
            ..Event::default()
        }))
    };
    live.frame(heard(vec![p.principal.as_bytes().to_vec()]));
    assert_eq!(shared.counts().refused, 0, "kept: fine");
    live.frame(heard(Vec::new()));
    assert_eq!(shared.counts().refused, 1, "a mention not kept");
}
