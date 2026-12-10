//! The registry's tests (split from `registry.rs`).

use std::collections::HashSet;

use kizuna_contract_identity::sessions::{self, Message as _};
use kizuna_module_identity::{Ended, SessionListener as _};

use super::*;

#[test]
fn sessions_are_counted_per_ip_and_removed_when_dropped() {
    let sessions = Sessions::default();
    let a: IpAddr = "203.0.113.1".parse().unwrap();
    let b: IpAddr = "203.0.113.2".parse().unwrap();
    let (one, _rx1) = sessions.register(a, "0.1.0", "macos", None);
    let (two, _rx2) = sessions.register(a, "0.1.0", "linux", None);
    let (three, _rx3) = sessions.register(b, "0.1.0", "windows", None);
    assert_eq!(
        (
            sessions.len(),
            sessions.count_from(a),
            sessions.count_from(b)
        ),
        (3, 2, 1)
    );
    let list = sessions.list();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].id, one.id().to_string(), "oldest first");
    drop(two);
    drop(three);
    assert_eq!(
        (
            sessions.len(),
            sessions.count_from(a),
            sessions.count_from(b)
        ),
        (1, 1, 0)
    );
    drop(one);
    assert_eq!(sessions.len(), 0);
}

#[test]
fn closing_signals_the_session_once() {
    let sessions = Sessions::default();
    let (reg, mut signals) =
        sessions.register("127.0.0.1".parse().unwrap(), "0.1.0", "macos", None);
    assert!(signals.closed.try_recv().is_err());
    assert!(sessions.close(reg.id()));
    assert!(signals.closed.try_recv().is_ok());
    assert!(!sessions.close(reg.id()), "already closing");
    assert!(!sessions.close(Uuid::now_v7()), "no such session");
}

fn caller(principal: Uuid, session: Uuid) -> Option<Caller> {
    Some(Caller { principal, session })
}

#[test]
fn an_ended_session_is_signed_out_and_the_persons_other_connections_hear_it() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let (ana, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let (mac, pc, bo_mac) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    // The Mac twice (two windows), the PC, Bo, and a signed-out app.
    let (_m1, mut mac1) = sessions.register(ip, "0.1.0", "macos", caller(ana, mac));
    let (_m2, mut mac2) = sessions.register(ip, "0.1.0", "macos", caller(ana, mac));
    let (_p, mut pc_rx) = sessions.register(ip, "0.1.0", "windows", caller(ana, pc));
    let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, bo_mac));
    let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
    assert_eq!(sessions.connected(ana), HashSet::from([mac, pc]));

    sessions.ended(
        &[Ended {
            principal_id: ana,
            session_id: mac,
        }],
        SessionEnd::Revoked,
    );
    for rx in [&mut mac1, &mut mac2] {
        assert_eq!(rx.signed_out.try_recv(), Ok(SignedOutReason::Revoked));
    }
    let pushed = pc_rx.events.try_recv().unwrap().push;
    assert_eq!(pushed.kind, sessions::SESSION_REVOKED);
    assert_eq!(
        sessions::SessionRevoked::decode(&*pushed.payload)
            .unwrap()
            .session_id,
        mac.as_bytes().to_vec()
    );
    assert!(pc_rx.signed_out.try_recv().is_err(), "the PC stays");
    assert!(bo_rx.events.try_recv().is_err(), "Bo hears nothing");
    assert!(nobody.events.try_recv().is_err());

    // Turned off at the identity server: told so.
    sessions.ended(
        &[Ended {
            principal_id: bo,
            session_id: bo_mac,
        }],
        SessionEnd::AccountDisabled,
    );
    assert_eq!(
        bo_rx.signed_out.try_recv(),
        Ok(SignedOutReason::AccountDisabled)
    );
}

#[test]
fn a_new_sign_in_is_announced_to_the_persons_other_connections_only() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let ana = Uuid::now_v7();
    let (mac, phone) = (Uuid::now_v7(), Uuid::now_v7());
    let (_m, mut mac_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, mac));
    let (_p, mut phone_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, phone));
    let new = sessions::Session {
        id: phone.as_bytes().to_vec(),
        device_name: "Phone".into(),
        ..Default::default()
    };
    sessions.opened(ana, &new, false);
    let pushed = mac_rx.events.try_recv().unwrap().push;
    assert_eq!(pushed.kind, sessions::SESSION_OPENED);
    assert_eq!(
        sessions::SessionOpened::decode(&*pushed.payload)
            .unwrap()
            .session
            .unwrap()
            .device_name,
        "Phone"
    );
    assert!(phone_rx.events.try_recv().is_err(), "not to itself");
}

#[test]
fn a_push_to_members_reaches_each_of_their_connections_but_the_senders() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let (ana, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (ana_mac, ana_pc) = (Uuid::now_v7(), Uuid::now_v7());
    let (_a1, mut mac) = sessions.register(ip, "0.1.0", "macos", caller(ana, ana_mac));
    let (_a2, mut pc) = sessions.register(ip, "0.1.0", "windows", caller(ana, ana_pc));
    let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, Uuid::now_v7()));
    let (_c, mut cy_rx) = sessions.register(ip, "0.1.0", "linux", caller(cy, Uuid::now_v7()));
    let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
    let push = Push::new("conversation.channel_created", b"x".to_vec());
    sessions.push_to_each(&[ana, bo], ana_mac, &push);
    assert!(mac.events.try_recv().is_err(), "the sender has the reply");
    assert_eq!(
        pc.events.try_recv().unwrap().push,
        push,
        "Ana's other device"
    );
    assert_eq!(bo_rx.events.try_recv().unwrap().push, push);
    assert!(cy_rx.events.try_recv().is_err(), "not a member");
    assert!(nobody.events.try_recv().is_err());
    sessions.push_to_each(&[], ana_mac, &push);
    assert!(pc.events.try_recv().is_err());
}

/// A message goes to the subscribed connections of the people who may
/// see it, the head to all their connections; a subscriber who isn't
/// one of them (lost `see` since subscribing) gets neither.
#[test]
fn a_message_reaches_subscribed_listeners_only() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let (ana, bo, cy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (ana_mac, bo_mac, cy_mac) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (a, mut ana_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, ana_mac));
    let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, bo_mac));
    let (c, mut cy_rx) = sessions.register(ip, "0.1.0", "macos", caller(cy, cy_mac));
    let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
    let (channel, other) = (Uuid::now_v7(), Uuid::now_v7());
    sessions.subscribe(a.id(), &[other, channel]);
    sessions.subscribe(c.id(), &[channel]);
    assert_eq!(sessions.subscribed(a.id()), [other, channel]);
    let mut principals = sessions.principals();
    principals.sort_unstable();
    let mut expected = vec![ana, bo, cy];
    expected.sort_unstable();
    assert_eq!(principals, expected, "signed in, each once");
    let message = Push::new("messaging.message_posted", b"m".to_vec());
    let head = Push {
        at: Some(At {
            workspace: None,
            channel,
            seq: 7,
        }),
        ..Push::new("messaging.channel_head_advanced", b"h".to_vec())
    };
    // Cy is subscribed but no longer a listener.
    sessions.publish(channel, &[ana, bo], &message, &head);
    assert_eq!(ana_rx.events.try_recv().unwrap().push, message);
    assert_eq!(ana_rx.events.try_recv().unwrap().push, head);
    assert_eq!(
        bo_rx.events.try_recv().unwrap().push,
        head,
        "not subscribed"
    );
    assert!(bo_rx.events.try_recv().is_err());
    assert!(cy_rx.events.try_recv().is_err(), "lost see: nothing");
    assert!(nobody.events.try_recv().is_err());
    // Subscriptions go with the connection.
    let cy_conn = c.id();
    drop(c);
    assert!(sessions.subscribed(cy_conn).is_empty());
    assert_eq!(sessions.principals().len(), 2);
    sessions.subscribe(a.id(), &[]);
    sessions.publish(channel, &[ana], &message, &head);
    assert_eq!(ana_rx.events.try_recv().unwrap().push, head, "unsubscribed");
    assert!(ana_rx.events.try_recv().is_err());
}

/// A full queue doesn't close the session: it falls behind (told at
/// once), what it misses isn't queued but stays numbered, and once it has
/// caught up it hears live again.
#[test]
fn a_connection_that_falls_behind_is_told_to_resync() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let ana = Uuid::now_v7();
    let (reg, mut slow) = sessions.register(ip, "0.1.0", "macos", caller(ana, Uuid::now_v7()));
    let new = sessions::Session::default();
    for _ in 0..=EVENT_QUEUE + 5 {
        sessions.opened(ana, &new, false);
    }
    assert!(slow.closed.try_recv().is_err(), "not closed");
    let told = slow.behind.notified();
    tokio::pin!(told);
    assert!(
        futures_util::FutureExt::now_or_never(told.as_mut()).is_some(),
        "told it fell behind"
    );
    let mut seqs = Vec::new();
    while let Ok(s) = slow.events.try_recv() {
        seqs.push(s.seq);
    }
    assert_eq!(
        seqs,
        (1..=EVENT_QUEUE as u64).collect::<Vec<_>>(),
        "the queue, in order"
    );
    sessions.caught_up(reg.id());
    sessions.opened(ana, &new, false);
    let next = slow.events.try_recv().unwrap();
    assert_eq!(
        next.seq,
        EVENT_QUEUE as u64 + 7,
        "numbering went on while behind"
    );
}

/// The 2.4 resume: a signed-in session whose connection went is kept,
/// hears and buffers what happens, and comes back on a new connection as
/// the same session with what it missed after the last seq its app got.
/// The token is good once (a new one comes back), for its own person and
/// sign-in only; nothing is lost and nothing comes twice.
#[test]
fn a_detached_session_is_resumed_with_what_it_missed() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let (ana, mac) = (Uuid::now_v7(), Uuid::now_v7());
    let who = Caller {
        principal: ana,
        session: mac,
    };
    let (reg, mut first) = sessions.register(ip, "0.1.0", "macos", Some(who));
    let token = reg.resume_token();
    assert_eq!(token.len(), RESUME_TOKEN_LEN);
    let id = reg.id();
    let channel = Uuid::now_v7();
    sessions.subscribe(id, &[channel]);
    let new = sessions::Session::default();
    sessions.opened(ana, &new, false);
    sessions.opened(ana, &new, false);
    assert_eq!(first.events.try_recv().unwrap().seq, 1, "the app got 1");
    reg.detach();
    assert_eq!(
        (sessions.len(), sessions.count_from(ip)),
        (0, 0),
        "not connected"
    );
    assert!(sessions.list().is_empty());
    assert!(sessions.connected(ana).is_empty());
    assert_eq!(sessions.principals(), vec![ana], "but still hearing");
    sessions.opened(ana, &new, false);

    // Someone else's sign-in can't use it.
    let stranger = Caller {
        principal: ana,
        session: Uuid::now_v7(),
    };
    assert!(
        sessions
            .resume(&token, 1, stranger, ip, "0.1.0", "macos")
            .is_none()
    );
    let (back, mut second) = sessions
        .resume(&token, 1, who, ip, "0.1.1", "macos")
        .unwrap();
    assert_eq!(back.id(), id, "the same session");
    assert_ne!(back.resume_token(), token, "a new token");
    let replayed: Vec<u64> = second.replay.iter().map(|s| s.seq).collect();
    assert_eq!(replayed, vec![2, 3], "what it missed, once");
    assert_eq!((sessions.len(), sessions.count_from(ip)), (1, 1));
    assert_eq!(sessions.subscribed(id), vec![channel], "still subscribed");
    sessions.opened(ana, &new, false);
    assert_eq!(second.events.try_recv().unwrap().seq, 4, "then live");
    assert!(
        sessions
            .resume(&token, 3, who, ip, "0.1.1", "macos")
            .is_none(),
        "a token resumes once"
    );
    // The old connection's end doesn't touch the resumed session.
    drop(first);
    assert_eq!(sessions.len(), 1);
    drop(back);
    assert_eq!(sessions.len(), 0);
    assert!(
        sessions
            .resume(&token, 4, who, ip, "0.1.1", "macos")
            .is_none()
    );
}

/// Resuming a session whose connection is still open (the app saw it die
/// before the server did) tells that connection to go, quietly; its end
/// leaves the resumed session alone. Asking for more than the buffer holds
/// lets the session go: the app resyncs.
#[test]
fn resuming_replaces_a_live_connection_and_a_gap_is_a_resync() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let who = Caller {
        principal: Uuid::now_v7(),
        session: Uuid::now_v7(),
    };
    let (old, mut old_rx) = sessions.register(ip, "0.1.0", "macos", Some(who));
    let token = old.resume_token();
    let (new, _new_rx) = sessions
        .resume(&token, 0, who, ip, "0.1.0", "macos")
        .unwrap();
    assert_eq!(old_rx.closed.try_recv(), Ok(Ending::Replaced));
    drop(old);
    assert_eq!(sessions.len(), 1, "the old end leaves it");
    let fresh = new.resume_token();
    new.detach();
    assert!(
        sessions
            .resume(&fresh, 9, who, ip, "0.1.0", "macos")
            .is_none(),
        "ahead of anything sent: not this session's"
    );
    assert!(
        sessions
            .resume(&fresh, 0, who, ip, "0.1.0", "macos")
            .is_none(),
        "let go after a failed resume"
    );
}

/// A signed-out app's session can't be resumed; a detached session whose
/// sign-in ends is let go at once.
#[test]
fn only_live_sign_ins_are_resumable() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let (anon, _rx) = sessions.register(ip, "0.1.0", "macos", None);
    assert!(anon.resume_token().is_empty());
    let anon_id = anon.id();
    anon.detach();
    assert!(sessions.subscribed(anon_id).is_empty() && sessions.principals().is_empty());

    let (ana, mac) = (Uuid::now_v7(), Uuid::now_v7());
    let who = Caller {
        principal: ana,
        session: mac,
    };
    let (reg, _rx) = sessions.register(ip, "0.1.0", "macos", Some(who));
    let token = reg.resume_token();
    reg.detach();
    sessions.ended(
        &[Ended {
            principal_id: ana,
            session_id: mac,
        }],
        SessionEnd::Revoked,
    );
    assert!(sessions.principals().is_empty());
    assert!(
        sessions
            .resume(&token, 0, who, ip, "0.1.0", "macos")
            .is_none()
    );
}

/// A heartbeat carries the heads of the session's channels published here.
#[test]
fn heads_of_a_sessions_channels_come_from_what_was_published() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let ana = Uuid::now_v7();
    let (reg, _rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, Uuid::now_v7()));
    let (a, b, quiet) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sessions.subscribe(reg.id(), &[a, b, quiet]);
    let head = |channel, seq| Push {
        at: Some(At {
            workspace: None,
            channel,
            seq,
        }),
        ..Push::new("messaging.channel_head_advanced", Vec::new())
    };
    let message = Push::new("messaging.message_posted", Vec::new());
    sessions.publish(a, &[ana], &message, &head(a, 3));
    sessions.publish(b, &[], &message, &head(b, 9));
    sessions.publish(a, &[ana], &message, &head(a, 2)); // late: no step back
    let mut heads = sessions.heads_of(reg.id());
    heads.sort_unstable();
    let mut expected = vec![(a, 3), (b, 9)];
    expected.sort_unstable();
    assert_eq!(heads, expected, "no head for the quiet channel");
}

/// Typing is live-only (O1): a connected session hears it unnumbered, a
/// resumed one never has it replayed (it would show "X is typing…" again
/// long after it ended), and a full queue drops it rather than fall
/// behind.
#[test]
fn typing_is_never_replayed_nor_makes_a_session_fall_behind() {
    use kizuna_contract_messaging::typing::TYPING_STARTED;

    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let (ana, mac) = (Uuid::now_v7(), Uuid::now_v7());
    let who = Caller {
        principal: ana,
        session: mac,
    };
    let (reg, mut first) = sessions.register(ip, "0.1.0", "macos", Some(who));
    let (id, token, channel) = (reg.id(), reg.resume_token(), Uuid::now_v7());
    sessions.subscribe(id, &[channel]);
    let typing = Push::new(TYPING_STARTED, vec![1]);
    let message = Push::new("messaging.message_posted", Vec::new());
    sessions.publish_to_subscribed(channel, &[ana], &message);
    sessions.publish_to_subscribed(channel, &[ana], &typing);
    let heard: Vec<(u64, &str)> = std::iter::from_fn(|| first.events.try_recv().ok())
        .map(|s| (s.seq, s.push.kind))
        .collect();
    assert_eq!(
        heard,
        [(1, "messaging.message_posted"), (0, TYPING_STARTED)]
    );

    // Detached: typing isn't kept for the replay; the message is.
    reg.detach();
    sessions.publish_to_subscribed(channel, &[ana], &typing);
    sessions.publish_to_subscribed(channel, &[ana], &message);
    let (back, mut second) = sessions
        .resume(&token, 1, who, ip, "0.1.0", "macos")
        .unwrap();
    let replayed: Vec<(u64, &str)> = second.replay.iter().map(|s| (s.seq, s.push.kind)).collect();
    assert_eq!(replayed, [(2, "messaging.message_posted")], "no typing");

    // A full queue drops typing; the session isn't behind.
    for _ in 0..EVENT_QUEUE {
        sessions.publish_to_subscribed(channel, &[ana], &message);
    }
    sessions.publish_to_subscribed(channel, &[ana], &typing);
    let told = second.behind.notified();
    tokio::pin!(told);
    assert!(
        futures_util::FutureExt::now_or_never(told.as_mut()).is_none(),
        "not behind"
    );
    let queued: Vec<u64> = std::iter::from_fn(|| second.events.try_recv().ok())
        .map(|s| s.seq)
        .collect();
    assert_eq!(queued, (3..3 + EVENT_QUEUE as u64).collect::<Vec<_>>());
    drop(back);
}
