//! Your messages on their way (slice 6.3).

use kizuna_client_core::backend::{ApiError, ErrorCode, Refusal, SendOptions};

use super::*;

fn outgoing(s: &Messages, channel: &str) -> Vec<(String, Delivery)> {
    s.outgoing(ch(channel))
        .map(|o| (o.body.text().to_owned(), o.delivery.clone()))
        .collect()
}

#[test]
fn messages_keep_the_channel_s_order_and_arrive_once() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    s.take_changed();
    for (id, seq) in [("c", 3), ("a", 1), ("b", 2), ("c", 3)] {
        s.pushed(&Push::MessagePosted(
            Box::new(message("general", id, seq)),
            None,
        ));
    }
    assert_eq!(seqs(&s, "general"), [1, 2, 3]);
    assert!(s.get(ch("random")).is_empty());
    let changed = s.take_changed();
    assert_eq!(
        changed[&ch("general")],
        [server("c"), server("a"), server("b")],
        "each once"
    );
    assert!(s.take_changed().is_empty());
    s.take_pages();

    // The reply to a send, then its push: once, by you.
    let local = s.asked_send(7, ch("general"), "mine".into(), me(), 5);
    assert!(s.sending_to(ch("general")));
    s.replied(7, &sent("d", 4));
    s.pushed(&Push::MessagePosted(
        Box::new(message("general", "d", 4)),
        None,
    ));
    assert_eq!(seqs(&s, "general"), [1, 2, 3, 4]);
    let d = &s.get(ch("general"))[3];
    assert_eq!(
        (d.author_id, d.text()),
        (me(), Some("mine")),
        "the first to arrive stays"
    );
    assert!(!s.sending_to(ch("general")));
    assert_eq!(s.outgoing(ch("general")).count(), 0);
    assert_eq!(s.take_sent(), [(ch("general"), local, mid("d"))]);
}

/// Slice 6.3: a message shows at once, sending; the reply makes it the
/// real message in its place, and it leaves the outbox.
#[test]
fn a_send_shows_at_once_then_becomes_the_message() {
    let c = Channel {
        name: "general",
        last: 2,
    };
    let (mut s, _) = opened(&c);
    s.take_changed();
    let local = s.asked_send(7, ch("general"), "hello".into(), me(), 5);
    assert!(local.to_string().starts_with(LOCAL_PREFIX));
    let o = s.outgoing_message(local).unwrap();
    assert_eq!(
        (o.channel, o.author, o.written_at_ms),
        (ch("general"), me(), 5)
    );
    assert_eq!(
        outgoing(&s, "general"),
        [("hello".to_owned(), Delivery::Sending)]
    );
    assert!(s.outgoing(ch("random")).next().is_none());
    assert_eq!(
        s.take_changed()[&ch("general")],
        [MessageKey::Local(local)],
        "shown as arrived live"
    );

    s.replied(7, &sent("m3", 3));
    assert_eq!(seqs(&s, "general"), [1, 2, 3]);
    assert_eq!(s.get(ch("general"))[2].author_id, me());
    assert!(s.outgoing_message(local).is_none());
    assert_eq!(s.take_changed()[&ch("general")], [server("m3")]);
    assert_eq!(s.take_sent(), [(ch("general"), local, mid("m3"))]);
    assert!(s.take_failed().is_empty());
    // Its push, after: still once.
    s.pushed(&Push::MessagePosted(
        Box::new(message("general", "m3", 3)),
        None,
    ));
    assert_eq!(seqs(&s, "general"), [1, 2, 3]);
    assert!(s.take_changed().is_empty());
}

/// Slice 6.3: the push of your message may come before the reply: the
/// message shows once, and the reply only takes it out of the outbox.
#[test]
fn your_push_before_the_reply_is_kept_once() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let local = s.asked_send(7, ch("general"), "hi".into(), me(), 5);
    let mut mine = message("general", "m1", 1);
    mine.author_id = me();
    mine.kind = MessageKind::Text("hi".into());
    s.pushed(&Push::MessagePosted(Box::new(mine), None));
    s.take_changed();
    s.replied(7, &sent("m1", 1));
    assert_eq!(seqs(&s, "general"), [1]);
    assert_eq!(s.outgoing(ch("general")).count(), 0);
    assert_eq!(
        s.take_changed()[&ch("general")],
        Vec::<MessageKey>::new(),
        "the outbox changed; nothing arrived twice"
    );
    assert_eq!(s.take_sent().len(), 1);
    assert!(s.outgoing_message(local).is_none());
}

/// Slice 6.3: refused, it stays failed with why; Retry goes again under
/// the same command (the same idempotency key) and the answer makes it the
/// message; a failed one can be discarded, never sent.
#[test]
fn a_failed_send_is_retried_under_its_command_or_discarded() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let first = s.asked_send(7, ch("general"), "one".into(), me(), 5);
    let second = s.asked_send(8, ch("general"), "two".into(), me(), 6);
    let unavailable = BackendError::Api(ApiError::new(
        ErrorCode::Unavailable,
        "The server couldn't take it just now.",
    ));
    s.replied(7, &Err(unavailable.clone()));
    s.replied(
        8,
        &Err(BackendError::Api(
            ApiError::new(ErrorCode::RateLimited, "Slow down")
                .with_retry_after(std::time::Duration::from_secs(1)),
        )),
    );
    assert_eq!(
        outgoing(&s, "general")[0],
        ("one".to_owned(), Delivery::Failed(unavailable.clone()))
    );
    assert!(!s.sending_to(ch("general")), "failed isn't on its way");
    assert_eq!(s.take_failed().len(), 2);
    assert!(s.get(ch("general")).is_empty());
    // A second answer to the same command changes nothing.
    s.replied(7, &sent("x", 1));
    assert!(s.get(ch("general")).is_empty());

    // Retry: the same command id, channel and text (the engine builds
    // the command).
    s.take_changed();
    assert_eq!(
        s.retry(first)
            .map(|o| (o.command_id(), o.channel, o.body.text().to_owned())),
        Some((Some(7), ch("general"), "one".to_owned()))
    );
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Sending);
    assert!(s.take_changed().contains_key(&ch("general")));
    assert_eq!(s.retry(first), None, "not failed now");
    assert!(!s.discard(first), "on its way: can't be deleted");
    // Refused again, then sent.
    s.replied(7, &Err(unavailable.clone()));
    assert!(s.retry(first).is_some());
    s.replied(7, &sent("m1", 1));
    assert_eq!(seqs(&s, "general"), [1]);
    assert_eq!(s.take_sent()[0].1, first);

    // Delete draft: gone, never sent.
    s.take_changed();
    assert!(s.discard(second));
    assert!(s.outgoing(ch("general")).next().is_none());
    assert!(s.take_changed().contains_key(&ch("general")));
    assert!(!s.discard(second));
    assert_eq!(s.retry(second), None);
    assert_eq!(s.retry(LocalId(99)), None);
}

/// Slice 6.3: several sends show in the order written; answers out of
/// order put each message in the channel's order, and the rest stay.
#[test]
fn several_sends_keep_their_order() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let ids: Vec<LocalId> = ["a", "b", "c"]
        .iter()
        .zip(10..)
        .map(|(text, command)| s.asked_send(command, ch("general"), (*text).into(), me(), 1))
        .collect();
    let texts =
        |s: &Messages| -> Vec<String> { outgoing(s, "general").into_iter().map(|o| o.0).collect() };
    assert_eq!(texts(&s), ["a", "b", "c"]);
    assert!(ids[0] < ids[1] && ids[1] < ids[2]);
    s.replied(11, &sent("mb", 2));
    assert_eq!(texts(&s), ["a", "c"]);
    s.replied(10, &sent("ma", 1));
    s.replied(12, &sent("mc", 3));
    let shown: Vec<_> = s.get(ch("general")).iter().map(|m| m.id).collect();
    assert_eq!(shown, [mid("ma"), mid("mb"), mid("mc")]);
    assert!(texts(&s).is_empty());
}

/// Slice 6.3: written while not connected, a send shows queued, then
/// sending once connected; signing out forgets your messages too (their
/// answers are ignored).
#[test]
fn queued_sends_go_out_on_connecting_and_signing_out_forgets_them() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let local = s.asked_send(7, ch("general"), "later".into(), me(), 1);
    s.queued(99);
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Sending);
    s.queued(7);
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Queued);
    assert!(s.sending_to(ch("general")));
    s.connected();
    assert_eq!(outgoing(&s, "general")[0].1, Delivery::Sending);

    assert_eq!(s.clear(), [ch("general")]);
    assert!(s.outgoing_message(local).is_none());
    s.replied(7, &sent("m1", 1));
    assert!(s.take_sent().is_empty());
    // Local ids stay unique.
    let next = s.asked_send(8, ch("general"), "again".into(), me(), 1);
    assert_ne!(next, local);
}

/// C17: a send that waits to go shows at once, sending; once it goes it
/// is answered like any other.
#[test]
fn a_waiting_send_shows_then_goes_as_its_command() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    s.take_changed();
    let local = s.asked_waiting_send(ch("general"), "later".into(), me(), 1);
    assert_eq!(
        outgoing(&s, "general"),
        [("later".to_owned(), Delivery::Sending)]
    );
    assert_eq!(s.outgoing_message(local).unwrap().command_id(), None);
    assert!(s.take_changed().contains_key(&ch("general")));
    // Answers to other commands don't touch it.
    s.replied(9, &sent("x", 1));
    assert_eq!(outgoing(&s, "general").len(), 1);
    assert!(s.sent_as(local, 9));
    assert!(!s.sent_as(local, 10), "goes once");
    s.replied(9, &sent("m1", 1));
    assert_eq!(seqs(&s, "general"), [1]);
    assert!(s.outgoing(ch("general")).next().is_none());
}

/// O4, F-C31: a send carries its render form, built once when written and
/// kept as the message's when it lands; one kept from an earlier run that
/// can't go by itself shows failed.
#[test]
fn a_send_s_form_is_built_once_and_a_kept_one_can_show_not_sent() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let local = s.asked_send(7, ch("general"), "hi <!here>".into(), me(), 1);
    let form = s.outgoing_message(local).unwrap().body.shared_form();
    assert_eq!(form.mentions().count(), 1, "the token is a mention");
    s.replied(7, &sent("m1", 1));
    let MessageKind::Text(body) = &s.get(ch("general"))[0].kind else {
        panic!("a text message")
    };
    assert!(
        std::sync::Arc::ptr_eq(&body.shared_form(), &form),
        "not built again"
    );

    let kept = s.asked_send_with(
        None,
        ch("general"),
        "kept".into(),
        SendOptions::default(),
        me(),
        2,
    );
    let why = BackendError::Refused(Refusal::NotConnected);
    assert!(!s.not_sent(local, why.clone()), "not one of yours now");
    assert!(s.not_sent(kept, why.clone()));
    assert_eq!(
        outgoing(&s, "general"),
        [("kept".to_owned(), Delivery::Failed(why))]
    );
    assert_eq!(s.all_outgoing().len(), 1);
    assert!(s.discard(kept));
}

/// O7: your message arriving (pushed, or in a page) before any answer,
/// or with none to come, known by its send's key (the engine's to match),
/// makes the send that message: it leaves the outbox, on its way or
/// failed, and a later answer finds nothing; one held waits for review.
#[test]
fn a_send_delivered_by_its_own_message_leaves_the_outbox() {
    let c = Channel {
        name: "general",
        last: 0,
    };
    let (mut s, _) = opened(&c);
    let lost = || {
        Err(BackendError::Api(ApiError::new(
            ErrorCode::Unavailable,
            "The connection dropped before the answer came.",
        )))
    };
    let local = s.asked_send(7, ch("general"), "hi".into(), me(), 5);
    s.take_changed();
    assert!(s.delivered(local, mid("m1")));
    assert!(s.outgoing_message(local).is_none());
    assert_eq!(s.take_sent(), [(ch("general"), local, mid("m1"))]);
    assert!(s.take_changed().contains_key(&ch("general")));
    assert!(!s.delivered(local, mid("m1")), "once");
    s.replied(7, &lost());
    assert!(s.take_failed().is_empty(), "its answer lost: never failed");

    // "Not sent" goes too; one held for review stays.
    let failed = s.asked_send(8, ch("general"), "two".into(), me(), 6);
    s.replied(8, &lost());
    assert_eq!(s.take_failed().len(), 1);
    assert!(s.delivered(failed, mid("m2")));
    assert!(s.outgoing_message(failed).is_none());
    let held = s.asked_send(9, ch("general"), "three".into(), me(), 7);
    s.replied(
        9,
        &Ok(Reply::Messaging(MessagingReply::MessageHeld {
            id: id("held"),
            created_at_ms: 8,
        })),
    );
    assert!(!s.delivered(held, mid("m3")));
    assert!(s.outgoing_message(held).is_some());
}
