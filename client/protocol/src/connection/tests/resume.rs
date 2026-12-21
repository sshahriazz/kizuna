//! Resuming (slice 2.4, O1): the next `Hello` carries the last
//! `Welcome`'s token and the newest event seq heard; a new person (or
//! nobody) never resumes the last one's session, and what they typed is
//! refused, never sent as the next (F-C17); the heartbeat's heads go to
//! the app.

use kizuna_client_core::backend::{Id, Lifecycle, Refusal, ServerInfo, SessionStart};
use kizuna_contract_envelope::{
    ChannelHead, Event as WireEvent, Heartbeat, Hello, SignedOut, SignedOutReason,
};

use super::*;

const FIRST: [u8; 32] = [1; 32];
const SECOND: [u8; 32] = [2; 32];

/// A `Welcome` giving resume token `token`, resumed or not, resyncing or
/// not.
fn welcome_with(token: &[u8], resumed: bool, resync: bool) -> Body {
    let Body::Welcome(mut w) = welcome(HB) else {
        unreachable!()
    };
    w.resume_token = token.to_vec();
    w.resumed = resumed;
    w.resync = resync;
    Body::Welcome(w)
}

/// An event this build doesn't know, numbered `seq`: nothing for the
/// app, but the server counted it.
fn numbered(seq: u64) -> Body {
    Body::Event(WireEvent {
        session_seq: seq,
        r#type: "something.newer".to_owned(),
        ..WireEvent::default()
    })
}

/// The next `Hello`, once the socket is up.
fn hello(rig: &mut Rig) -> Hello {
    match written(&rig.up()).as_slice() {
        [Body::Hello(hello)] => hello.clone(),
        other => panic!("hello, saw {other:?}"),
    }
}

/// How the `Welcome` among `outputs` says the session began.
fn start(outputs: &[Output]) -> SessionStart {
    events(outputs)
        .into_iter()
        .find_map(|e| match e {
            Event::Welcome(ServerInfo { start, .. }) => Some(start),
            _ => None,
        })
        .unwrap_or_else(|| panic!("welcomed, saw {outputs:?}"))
}

/// Lost, and the wait over: the next socket is opening.
fn blip(rig: &mut Rig) {
    reconnecting(&rig.lose());
    rig.wake();
}

#[test]
fn the_next_hello_resumes_with_the_last_token_and_seq() {
    let mut rig = Rig::with(Some("kzs_me"), 1);
    hello(&mut rig);
    assert_eq!(
        start(&rig.say(welcome_with(&FIRST, false, false))),
        SessionStart::New
    );
    // Out of order, and one this build can't read: the newest counts.
    for seq in [1, 3, 2, 5] {
        assert!(rig.say(numbered(seq)).is_empty());
    }
    blip(&mut rig);
    let again = hello(&mut rig);
    assert_eq!(again.session_token, b"kzs_me");
    assert_eq!(again.resume_token, FIRST);
    assert_eq!(again.last_session_seq, 5);

    // Resumed: the seqs go on, under the rotated token.
    let resumed = rig.say(welcome_with(&SECOND, true, false));
    assert_eq!(start(&resumed), SessionStart::Resumed);
    rig.say(numbered(6));
    blip(&mut rig);
    let third = hello(&mut rig);
    assert_eq!(
        (third.resume_token.as_slice(), third.last_session_seq),
        (SECOND.as_slice(), 6)
    );
}

/// O6: a connection that replaces one on the same session (the live
/// backend's restart after its thread panicked) is handed the session to
/// resume, so its first `Hello` resumes it; signed out there is none to
/// hand, and the ticket never shows its token.
#[test]
fn a_new_connection_handed_the_ticket_resumes_the_session() {
    let mut rig = Rig::with(Some("kzs_me"), 1);
    assert_eq!(rig.conn.resume_ticket(), None, "never welcomed");
    hello(&mut rig);
    rig.say(welcome_with(&FIRST, false, false));
    rig.say(numbered(9));
    let ticket = rig.conn.resume_ticket().expect("a session to resume");
    assert_eq!(format!("{ticket:?}"), "ResumeTicket { seen: 9, .. }");

    let mut next = Rig::with(Some("kzs_me"), 2);
    next.conn.resume_from(ticket.clone());
    let hello = hello(&mut next);
    assert_eq!(
        (hello.resume_token.as_slice(), hello.last_session_seq),
        (FIRST.as_slice(), 9)
    );

    // Signed out: nothing to resume, and nothing taken.
    let mut nobody = Rig::with(None, 3);
    assert_eq!(nobody.conn.resume_ticket(), None);
    nobody.conn.resume_from(ticket);
    let Body::Hello(plain) = written(&nobody.up())[0].clone() else {
        panic!("hello")
    };
    assert!(plain.resume_token.is_empty());
}

#[test]
fn a_session_not_resumed_starts_its_seqs_over() {
    let mut rig = Rig::with(Some("kzs_me"), 1);
    hello(&mut rig);
    rig.say(welcome_with(&FIRST, false, false));
    rig.say(numbered(40));
    blip(&mut rig);
    hello(&mut rig);
    // Too late, or the events no longer kept: a new session.
    let resync = rig.say(welcome_with(&SECOND, false, true));
    assert_eq!(start(&resync), SessionStart::Resync);
    blip(&mut rig);
    let next = hello(&mut rig);
    assert_eq!(next.resume_token, SECOND);
    assert_eq!(next.last_session_seq, 0, "nothing heard in the new one");
    rig.say(welcome_with(&FIRST, true, false));
    rig.say(numbered(1));
    blip(&mut rig);
    assert_eq!(hello(&mut rig).last_session_seq, 1);
}

/// O1: a resumed welcome names where its replay ends; past that seq (at
/// once when nothing was missed) the app hears `Replayed`, once. A new or
/// resynced session never says it, and a replay cut short is forgotten.
#[test]
fn the_end_of_a_resumes_replay_is_told_once() {
    let replaying = |token: &[u8], last: u64| {
        let Body::Welcome(mut w) = welcome_with(token, true, false) else {
            unreachable!()
        };
        w.replay_last_seq = last;
        Body::Welcome(w)
    };
    let mut rig = Rig::with(Some("kzs_me"), 1);
    hello(&mut rig);
    let new = events(&rig.say(welcome_with(&FIRST, false, false)));
    assert!(!new.contains(&Event::Replayed), "{new:?}");
    rig.say(numbered(4));
    blip(&mut rig);
    hello(&mut rig);

    // 5 to 7 missed: told once 7 is in, after it.
    let welcomed = events(&rig.say(replaying(&SECOND, 7)));
    assert!(!welcomed.contains(&Event::Replayed), "{welcomed:?}");
    assert!(rig.say(numbered(5)).is_empty());
    assert!(rig.say(numbered(6)).is_empty());
    assert_eq!(events(&rig.say(numbered(7))), [Event::Replayed]);
    assert!(rig.say(numbered(8)).is_empty(), "once");

    // Nothing missed: at once, after the welcome.
    blip(&mut rig);
    hello(&mut rig);
    let at_once = events(&rig.say(replaying(&FIRST, 0)));
    assert_eq!(at_once.last(), Some(&Event::Replayed), "{at_once:?}");

    // Lost mid-replay, then a session that couldn't be resumed: nothing
    // is awaited any more.
    blip(&mut rig);
    hello(&mut rig);
    rig.say(replaying(&SECOND, 12));
    rig.say(numbered(10));
    blip(&mut rig);
    hello(&mut rig);
    let resync = events(&rig.say(welcome_with(&FIRST, false, true)));
    assert!(!resync.contains(&Event::Replayed), "{resync:?}");
    assert!(rig.say(numbered(12)).is_empty(), "no replay awaited");
}

#[test]
fn signed_out_nothing_is_resumed() {
    let mut rig = Rig::new();
    hello(&mut rig);
    // A server that gave a token anyway isn't believed.
    rig.say(welcome_with(&FIRST, false, false));
    rig.say(numbered(3));
    blip(&mut rig);
    let next = hello(&mut rig);
    assert!(next.session_token.is_empty());
    assert!(next.resume_token.is_empty());
    assert_eq!(next.last_session_seq, 0);
}

#[test]
fn a_new_person_never_resumes_the_last_ones_session() {
    // A sign-in change: the next Hello is the new person's alone.
    let mut rig = Rig::with(Some("kzs_ana"), 1);
    hello(&mut rig);
    rig.say(welcome_with(&FIRST, false, false));
    rig.say(numbered(9));
    rig.conn.set_session(Some("kzs_ben".to_owned()), rig.now);
    rig.take();
    let ben = hello(&mut rig);
    assert_eq!(ben.session_token, b"kzs_ben");
    assert!(ben.resume_token.is_empty());
    assert_eq!(ben.last_session_seq, 0);

    // The same token again (no change): the session is still resumed.
    rig.say(welcome_with(&SECOND, false, false));
    rig.conn.set_session(Some("kzs_ben".to_owned()), rig.now);
    rig.take();
    assert_eq!(hello(&mut rig).resume_token, SECOND);

    // Signed out by the server: gone too.
    rig.say(welcome_with(&FIRST, true, false));
    rig.say(control(control::Action::SignedOut(SignedOut {
        reason: SignedOutReason::Revoked.into(),
    })));
    let after = hello(&mut rig);
    assert!(after.session_token.is_empty() && after.resume_token.is_empty());
}

#[test]
fn waking_from_a_short_sleep_resumes() {
    let mut rig = Rig::with(Some("kzs_me"), 1);
    hello(&mut rig);
    rig.say(welcome_with(&FIRST, false, false));
    rig.say(numbered(2));
    rig.conn.lifecycle(Lifecycle::Suspend, rig.now);
    rig.take();
    rig.set(5_000);
    rig.conn.lifecycle(Lifecycle::Resume, rig.now);
    rig.take();
    let awake = hello(&mut rig);
    assert_eq!(
        (awake.resume_token.as_slice(), awake.last_session_seq),
        (FIRST.as_slice(), 2)
    );
}

/// F-C17: commands on their way or waiting when the person changes are
/// answered with a refusal, in id order, and never written under the new
/// token.
#[test]
fn commands_typed_as_one_person_are_refused_not_sent_as_the_next() {
    let refused = |id| Event::Reply(id, Err(Refusal::NotConnected.into()));
    for during in ["open", "waiting", "asleep"] {
        let mut rig = Rig::with(Some("kzs_ana"), 1);
        rig.admit();
        rig.send(1, Command::Ping);
        match during {
            "open" => {}
            "waiting" => {
                reconnecting(&rig.lose());
            }
            _ => {
                rig.conn.lifecycle(Lifecycle::Suspend, rig.now);
                rig.take();
            }
        }
        if during != "open" {
            assert_eq!(events(&rig.send(2, Command::Ping)), [Event::Queued(2)]);
        }
        rig.conn.set_session(Some("kzs_ben".to_owned()), rig.now);
        let changed = events(&rig.take());
        let expected: Vec<Event> = if during == "open" {
            vec![refused(1), Event::Status(Status::Connecting)]
        } else if during == "waiting" {
            vec![refused(1), refused(2), Event::Status(Status::Connecting)]
        } else {
            // Asleep: refused now; it connects as Ben once awake.
            vec![refused(1), refused(2)]
        };
        assert_eq!(changed, expected, "{during}");
        if during == "asleep" {
            rig.conn.lifecycle(Lifecycle::Resume, rig.now);
            rig.take();
        }
        let welcomed = rig.admit();
        assert!(commands(&welcomed).is_empty(), "{during}: none go as Ben");
        assert!(rig.say(ok(1)).is_empty(), "nothing waits on it any more");
    }

    // The same token: nothing is refused, and they go again.
    let mut rig = Rig::with(Some("kzs_ana"), 1);
    rig.admit();
    rig.send(1, Command::Ping);
    reconnecting(&rig.lose());
    rig.conn.set_session(Some("kzs_ana".to_owned()), rig.now);
    assert_eq!(events(&rig.take()), [Event::Status(Status::Connecting)]);
    assert_eq!(ids(&rig.admit()), [1]);
}

#[test]
fn the_heartbeat_heads_go_to_the_app() {
    let mut rig = Rig::new();
    rig.admit();
    let general: Vec<u8> = (1..=16).collect();
    let beat = |heads: Vec<ChannelHead>| Body::Heartbeat(Heartbeat { heads });
    let said = rig.say(beat(vec![
        ChannelHead {
            channel_id: general.clone(),
            seq: 7,
        },
        ChannelHead {
            channel_id: vec![1, 2],
            seq: 3,
        },
    ]));
    let id = Id::from_bytes(general.try_into().unwrap());
    assert!(
        matches!(said.as_slice(), [Output::Warn(_), Output::Event(e)]
            if **e == Event::Heads(vec![(id, 7)])),
        "{said:?}"
    );
    assert!(rig.say(beat(Vec::new())).is_empty(), "no heads, nothing");
}
