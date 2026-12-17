//! The registry's fan-out of a new message (split from
//! `registry_tests.rs`): to whom it goes, its author's own copy (O7), and
//! the heads a heartbeat carries.

use super::tests::caller;
use super::*;

/// A message goes to the subscribed connections of the people who may
/// see it (its author's own copy to theirs, O7), the head to all their
/// connections; a subscriber who isn't one of them (lost `see` since
/// subscribing) gets neither.
#[test]
fn a_message_reaches_subscribed_listeners_only() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let [ana, bo, cy, dee]: [Uuid; 4] = std::array::from_fn(|_| Uuid::now_v7());
    let (ana_mac, bo_mac, cy_mac) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (a, mut ana_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, ana_mac));
    let (_b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, bo_mac));
    let (c, mut cy_rx) = sessions.register(ip, "0.1.0", "macos", caller(cy, cy_mac));
    let (d, mut dee_rx) = sessions.register(ip, "0.1.0", "linux", caller(dee, Uuid::now_v7()));
    let (_n, mut nobody) = sessions.register(ip, "0.1.0", "linux", None);
    let (channel, other) = (Uuid::now_v7(), Uuid::now_v7());
    sessions.subscribe(a.id(), &[other, channel]);
    sessions.subscribe(c.id(), &[channel]);
    sessions.subscribe(d.id(), &[channel]);
    assert_eq!(sessions.subscribed(a.id()), [other, channel]);
    let mut principals = sessions.principals();
    principals.sort_unstable();
    let mut expected = vec![ana, bo, cy, dee];
    expected.sort_unstable();
    assert_eq!(principals, expected, "signed in, each once");
    let message = Push::new("messaging.message_posted", b"m".to_vec());
    let mine = Push::new("messaging.message_posted", b"keyed".to_vec());
    let head = Push {
        at: Some(At {
            workspace: None,
            channel,
            seq: 7,
        }),
        ..Push::new("messaging.channel_head_advanced", b"h".to_vec())
    };
    // Ana wrote it; Cy is subscribed but no longer a listener.
    let copies = Copies {
        all: &message,
        own: Some((ana, &mine)),
    };
    sessions.publish(channel, &[ana, bo, dee], copies, &head);
    assert_eq!(ana_rx.events.try_recv().unwrap().push, mine, "her own");
    assert_eq!(ana_rx.events.try_recv().unwrap().push, head);
    assert_eq!(dee_rx.events.try_recv().unwrap().push, message, "not hers");
    assert_eq!(dee_rx.events.try_recv().unwrap().push, head);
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
    assert_eq!(sessions.principals().len(), 3);
    sessions.subscribe(a.id(), &[]);
    sessions.publish(channel, &[ana], Copies::same(&message), &head);
    assert_eq!(ana_rx.events.try_recv().unwrap().push, head, "unsubscribed");
    assert!(ana_rx.events.try_recv().is_err());
}

/// A thread reply (9.3) goes to the thread's subscribers who may see it,
/// its author's sessions their own copy (O7), with the thread's head
/// noted for heartbeats.
#[test]
fn a_thread_reply_reaches_its_subscribers_the_author_with_their_own_copy() {
    let sessions = Sessions::default();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let [ana, bo, cy]: [Uuid; 3] = std::array::from_fn(|_| Uuid::now_v7());
    let (a, mut ana_rx) = sessions.register(ip, "0.1.0", "macos", caller(ana, Uuid::now_v7()));
    let (b, mut bo_rx) = sessions.register(ip, "0.1.0", "macos", caller(bo, Uuid::now_v7()));
    let (_c, mut cy_rx) = sessions.register(ip, "0.1.0", "macos", caller(cy, Uuid::now_v7()));
    let thread = Uuid::now_v7();
    sessions.subscribe(a.id(), &[thread]);
    sessions.subscribe(b.id(), &[thread]);
    let reply = Push {
        at: Some(At {
            workspace: None,
            channel: thread,
            seq: 4,
        }),
        ..Push::new("messaging.message_posted", b"r".to_vec())
    };
    let mine = Push {
        payload: Arc::from(b"keyed".as_slice()),
        ..reply.clone()
    };
    let copies = Copies {
        all: &reply,
        own: Some((ana, &mine)),
    };
    // Cy may see it but didn't subscribe.
    sessions.publish_copies_to_subscribed(thread, &[ana, bo, cy], copies);
    assert_eq!(ana_rx.events.try_recv().unwrap().push, mine, "her own");
    assert_eq!(bo_rx.events.try_recv().unwrap().push, reply, "not his");
    assert!(ana_rx.events.try_recv().is_err() && bo_rx.events.try_recv().is_err());
    assert!(cy_rx.events.try_recv().is_err(), "not subscribed");
    assert_eq!(sessions.heads_of(a.id()), [(thread, 4)]);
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
    let message = Copies::same(&message);
    sessions.publish(a, &[ana], message, &head(a, 3));
    sessions.publish(b, &[], message, &head(b, 9));
    sessions.publish(a, &[ana], message, &head(a, 2)); // late: no step back
    let mut heads = sessions.heads_of(reg.id());
    heads.sort_unstable();
    let mut expected = vec![(a, 3), (b, 9)];
    expected.sort_unstable();
    assert_eq!(heads, expected, "no head for the quiet channel");
}
