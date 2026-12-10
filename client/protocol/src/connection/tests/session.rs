//! An open connection: heartbeats and pings, a silent server, replies and
//! pushes.

use kizuna_client_core::backend::{BackendError, Id, Push, Reply};
use kizuna_contract_envelope::{Error, ErrorCode, Event as WireEvent, Heartbeat};
use kizuna_contract_identity::sessions::{self, Message as _};

use super::super::{CONNECT_TIMEOUT, GOODBYE_TIMEOUT};
use super::*;

/// The pings among `outputs`: (id, key).
fn pings(outputs: &[Output]) -> Vec<(u64, Vec<u8>)> {
    written(outputs)
        .into_iter()
        .filter_map(|b| match b {
            Body::Command(c) if c.req_id & PING_BIT != 0 => {
                assert_eq!(c.r#type, "gateway.ping");
                Some((c.req_id, c.idempotency_key))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn heartbeats_and_pings_go_out_every_interval() {
    let mut rig = Rig::new();
    rig.admit();
    assert_eq!(rig.conn.next_wake(), Some(at(100)));
    assert!(rig.at(99).is_empty());

    let beat = rig.at(100);
    let bodies = written(&beat);
    assert!(
        matches!(bodies.as_slice(), [Body::Heartbeat(_), Body::Command(_)]),
        "{bodies:?}"
    );
    assert_eq!(pings(&beat), [(PING_BIT | 1, Vec::new())], "no key");
    assert_eq!(rig.conn.next_wake(), Some(at(200)));

    // The round trip, measured again.
    rig.set(130);
    assert_eq!(
        events(&rig.say(ok(PING_BIT | 1))),
        [Event::Status(Status::Connected { rtt: ms(30) })]
    );
    // Answered twice, or never sent: nothing.
    assert!(rig.say(ok(PING_BIT | 1)).is_empty());
    assert!(rig.say(ok(PING_BIT | 77)).is_empty());

    assert_eq!(pings(&rig.at(200)), [(PING_BIT | 2, Vec::new())]);
}

#[test]
fn a_silent_server_is_left_after_two_and_a_half_beats() {
    let mut rig = Rig::new();
    let socket = rig.socket;
    rig.admit();
    rig.at(100);
    rig.at(200);
    // Checked at the beats only: 300 ms of silence at the third.
    let lost = rig.at(300);
    assert_eq!(lost.first(), Some(&Output::Abandon(socket)), "no goodbye");
    assert!(written(&lost).is_empty(), "no beat");
    assert_eq!(reconnecting(&lost).0, 1);

    // Heard at 130: still there at 300 (170 ms), gone at 400.
    let mut rig = Rig::new();
    rig.admit();
    rig.at(100);
    rig.set(130);
    rig.say(ok(PING_BIT | 1));
    rig.at(200);
    assert_eq!(pings(&rig.at(300)).len(), 1);
    assert_eq!(reconnecting(&rig.at(400)).0, 1);

    // The boundary: silent exactly 2½ intervals at a beat is gone, a
    // millisecond less is not.
    for (heard, lost_at) in [(50, 300), (51, 400)] {
        let mut rig = Rig::new();
        rig.admit();
        rig.set(heard);
        rig.say(Body::Heartbeat(Heartbeat::default()));
        for beat in (100..lost_at).step_by(100) {
            assert_eq!(pings(&rig.at(beat)).len(), 1, "{heard}: alive at {beat}");
        }
        assert_eq!(reconnecting(&rig.at(lost_at)).0, 1, "{heard}");
    }
}

#[test]
fn a_ping_unanswered_for_two_and_a_half_intervals_is_forgotten() {
    let mut rig = Rig::new();
    rig.admit();
    // Sent at 100; the server keeps talking but never answers it.
    assert_eq!(pings(&rig.at(100)), [(PING_BIT | 1, Vec::new())]);
    for beat in [200, 300, 400] {
        rig.set(beat - 10);
        rig.say(Body::Heartbeat(Heartbeat::default()));
        assert_eq!(pings(&rig.at(beat)).len(), 1, "alive at {beat}");
    }
    // At 400 it was 300 ms old: gone, so a late answer measures nothing.
    rig.set(410);
    assert!(rig.say(ok(PING_BIT | 1)).is_empty());
    // A younger one (sent at 400) still counts.
    assert_eq!(
        events(&rig.say(ok(PING_BIT | 4))),
        [Event::Status(Status::Connected { rtt: ms(10) })]
    );
}

#[test]
fn anything_heard_keeps_it_alive() {
    for frames in [true, false] {
        let mut rig = Rig::new();
        rig.admit();
        let mut t = 0;
        while t < 2_000 {
            t += 40;
            while rig.conn.next_wake().is_some_and(|w| w <= at(t)) {
                let woken = rig.wake();
                assert!(events(&woken).is_empty(), "{woken:?}");
            }
            rig.set(t);
            if frames {
                rig.say(Body::Heartbeat(Heartbeat::default()));
            } else {
                // A WebSocket ping or pong, or text.
                rig.conn.heard(rig.socket, rig.now);
            }
        }
    }
}

#[test]
fn a_late_beat_puts_the_next_one_an_interval_after_it() {
    let mut rig = Rig::new();
    rig.admit();
    rig.at(100);
    assert_eq!(rig.conn.next_wake(), Some(at(200)));
    // A few milliseconds late is on time…
    rig.at(204);
    assert_eq!(rig.conn.next_wake(), Some(at(300)));
    rig.say(Body::Heartbeat(Heartbeat::default()));
    // …more is late: one beat, and the next an interval later.
    let late = rig.at(360);
    assert_eq!(pings(&late).len(), 1, "one beat, not two");
    assert_eq!(rig.conn.next_wake(), Some(at(460)));
}

#[test]
fn replies_answer_their_commands() {
    let mut rig = Rig::new();
    rig.admit();
    let out = rig.send(1, Command::Ping);
    let [sent] = commands(&out).try_into().unwrap();
    assert_eq!((sent.req_id, sent.r#type.as_str()), (1, "gateway.ping"));
    assert_eq!(sent.idempotency_key, key(1), "the run's prefix and the id");
    assert!(events(&out).is_empty(), "sent, not queued");

    assert_eq!(events(&rig.say(ok(1))), [Event::Reply(1, Ok(Reply::Pong))]);
    assert!(rig.say(ok(1)).is_empty(), "answered once");
    assert!(rig.say(ok(9)).is_empty(), "never sent");

    rig.send(2, Command::Ping);
    let refused = Error {
        code: ErrorCode::RateLimited.into(),
        message: "Slow down".to_owned(),
        retry_after_ms: 1_500,
        error_id: "e".to_owned(),
    };
    let answer = Body::Reply(WireReply {
        req_id: 2,
        result: Some(reply::Result::Error(refused)),
    });
    let refused = events(&rig.say(answer));
    let [Event::Reply(2, Err(BackendError::Api(why)))] = refused.as_slice() else {
        panic!("refused")
    };
    assert_eq!(why.retry_after, Some(ms(1_500)));
}

#[test]
fn pushes_arrive_and_ones_this_build_cant_read_are_skipped() {
    let mut rig = Rig::new();
    rig.admit();
    let pc: Vec<u8> = (0..16).collect();
    let push = |kind: &str, payload: Vec<u8>| {
        Body::Event(WireEvent {
            session_seq: 1,
            r#type: kind.to_owned(),
            payload,
            ..WireEvent::default()
        })
    };
    let revoked = sessions::SessionRevoked {
        session_id: pc.clone(),
    };
    assert_eq!(
        events(&rig.say(push(sessions::SESSION_REVOKED, revoked.encode_to_vec()))),
        [Event::Pushed(Push::SessionRevoked {
            id: Id::from_bytes(pc.try_into().unwrap())
        })]
    );
    assert!(rig.say(push("something.newer", Vec::new())).is_empty());
    let bad = sessions::SessionRevoked {
        session_id: vec![1, 2],
    };
    let skipped = rig.say(push(sessions::SESSION_REVOKED, bad.encode_to_vec()));
    assert!(
        matches!(skipped.as_slice(), [Output::Warn(w)] if w.contains("bad id")),
        "{skipped:?}"
    );
}

#[test]
fn an_unreadable_frame_closes_the_connection() {
    let mut rig = Rig::new();
    let socket = rig.socket;
    rig.admit();
    let lost = rig.raw(&[0xff, 0xff, 0xff]);
    assert_eq!(lost.first(), Some(&Output::Close(socket)), "with a goodbye");
    assert_eq!(reconnecting(&lost).0, 1);
}

/// C10 review: the host's writes are bounded. While opening, by the
/// connect deadline (the `Hello` is part of opening); open, by one
/// heartbeat; a socket let go of (its goodbye), by `GOODBYE_TIMEOUT`.
#[test]
fn writes_are_bounded_by_the_opening_deadline_then_a_heartbeat() {
    let mut rig = Rig::new();
    let first = rig.socket;
    assert_eq!(rig.conn.write_limit(first, at(0)), CONNECT_TIMEOUT);
    rig.set(4_000);
    assert_eq!(rig.conn.write_limit(first, rig.now), ms(6_000));
    assert_eq!(rig.conn.write_limit(first, at(20_000)), Duration::ZERO);
    rig.admit();
    assert_eq!(rig.conn.write_limit(first, rig.now), ms(u64::from(HB)));
    rig.lose();
    assert_eq!(rig.conn.write_limit(first, rig.now), GOODBYE_TIMEOUT);
}
