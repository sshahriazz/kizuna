//! Changes to loaded messages (C22): pushed or answered, applied in place,
//! their seqs accounted for; quotes, threads and link cards; held sends;
//! slow mode; resync; heads not known yet (C23).

use kizuna_client_core::backend::messaging::limits;
use kizuna_client_core::backend::{
    ApiError, ChannelCursor, ChannelDelta, ChannelDeltas, ErrorCode, HeldMessage, HeldStatus,
    LinkCard, LinkCards, MessageGone, PinChange, ReactionChange, ReactionCount, SendOptions,
    ThreadStart,
};

use super::*;

fn reply(reply: MessagingReply) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(reply))
}

fn reacted(person: PersonId, count: u32) -> ReactionChange {
    ReactionChange {
        channel: ch("general"),
        message: mid("m2"),
        emoji: "👍".into(),
        person,
        count,
    }
}

/// Slices 7.1 and 7.3: an edit replaces the message (its "me" kept), a
/// delete leaves its tombstone, reactions count with "me" for the person.
#[test]
fn pushed_edits_deletes_and_reactions_change_the_loaded_message() {
    let (mut s, _) = opened(&Channel {
        name: "general",
        last: 3,
    });
    s.set_me(Some(me()));
    s.take_changed();
    s.pushed(&Push::ReactionAdded(reacted(me(), 1)));
    s.pushed(&Push::ReactionAdded(reacted(person("mei"), 2)));
    let reactions = |s: &Messages| s.get(ch("general"))[1].reactions.clone();
    assert_eq!(
        reactions(&s),
        [ReactionCount {
            emoji: "👍".into(),
            count: 2,
            me: true
        }],
        "Mei's didn't make it not yours"
    );
    let mut edited = message("general", "m2", 2);
    edited.kind = MessageKind::Text("better".into());
    edited.edited_at_ms = Some(7);
    edited.set_reaction("👍", 2, Some(false));
    s.pushed(&Push::MessageEdited(Box::new(edited)));
    let m = &s.get(ch("general"))[1];
    assert_eq!((m.text(), m.edited_at_ms), (Some("better"), Some(7)));
    assert!(reactions(&s)[0].me, "events don't say: kept");
    s.pushed(&Push::ReactionRemoved(reacted(me(), 0)));
    assert!(reactions(&s).is_empty());
    s.pushed(&Push::MessageDeleted(MessageGone {
        channel: ch("general"),
        message: mid("m2"),
    }));
    assert_eq!(s.get(ch("general"))[1].kind, MessageKind::Deleted);
    assert!(s.take_changed().contains_key(&ch("general")));
}

/// Your change answered applies at once, and its seq closes the gap it
/// left: the next message follows on without a page.
#[test]
fn your_changes_apply_when_answered_and_leave_no_gap() {
    let (mut s, mut next) = opened(&Channel {
        name: "general",
        last: 3,
    });
    s.asked_change(7, ch("general"), mid("m3"), MessageChange::Pin(true));
    s.asked_change(
        8,
        ch("general"),
        mid("m1"),
        MessageChange::Edit("hi".into()),
    );
    s.replied(
        7,
        &reply(MessagingReply::Pinned {
            changed: true,
            seq: 4,
            pin_count: 1,
        }),
    );
    s.replied(
        8,
        &reply(MessagingReply::Edited {
            changed: true,
            seq: 5,
            edited_at_ms: 9,
        }),
    );
    assert!(s.get(ch("general"))[2].pinned);
    assert_eq!(s.get(ch("general"))[0].text(), Some("hi"));
    s.pushed(&Push::MessagePosted(
        Box::new(message("general", "m6", 6)),
        None,
    ));
    assert_eq!(seqs(&s, "general"), [1, 2, 3, 6]);
    assert!(send(&mut s, &mut next).is_empty(), "no gap to fill");
    assert_eq!(window(&s, "general").last_seq(), 6);

    // Someone else's pin: its seq is in the push.
    s.pushed(&Push::MessagePinned(PinChange {
        channel: ch("general"),
        message: mid("m6"),
        person: person("mei"),
        pin_count: 2,
        seq: 7,
    }));
    s.pushed(&Push::MessagePosted(
        Box::new(message("general", "m8", 8)),
        None,
    ));
    assert!(send(&mut s, &mut next).is_empty());
    assert!(s.get(ch("general"))[3].pinned);
}

/// Slices 7.2, 9.3 and 11.3: a reply's original comes with it; a thread
/// started and replied to is known by its root; cards replace.
#[test]
fn quotes_threads_and_cards_are_kept() {
    let (mut s, _) = opened(&Channel {
        name: "general",
        last: 2,
    });
    let original = message("general", "old", 1);
    let mut answer = message("general", "m3", 3);
    answer.reply_to = Some(original.id);
    s.pushed(&Push::MessagePosted(
        Box::new(answer),
        Some(Box::new(original.clone())),
    ));
    assert_eq!(s.quoted(original.id), Some(&original));

    s.pushed(&Push::ThreadStarted(ThreadStart {
        channel: ch("general"),
        message: mid("m3"),
        thread: ch("thread"),
        seq: 4,
    }));
    assert_eq!(s.get(ch("general"))[2].thread, Some(ch("thread")));
    assert_eq!(s.thread(mid("m3")).map(|t| t.reply_count), Some(0));
    s.pushed(&Push::ThreadUpdated(ThreadSummary {
        thread: ch("thread"),
        channel: ch("general"),
        root: mid("m3"),
        reply_count: 2,
        last_reply_at_ms: 5,
        recent_authors: vec![person("mei")],
        last_message_seq: 2,
    }));
    assert_eq!(s.thread(mid("m3")).map(|t| t.reply_count), Some(2));
    assert!(s.take_authors().contains(&person("mei")));

    let card = LinkCard {
        url: "https://example.com".into(),
        site: "Example".into(),
        title: "Hi".into(),
        description: String::new(),
    };
    s.pushed(&Push::LinkCardsUpdated(LinkCards {
        channel: ch("general"),
        message: mid("m3"),
        seq: 5,
        cards: vec![card.clone()],
    }));
    assert_eq!(s.get(ch("general"))[2].link_cards, [card]);
    assert_eq!(window(&s, "general").last_seq(), 5);
}

/// Slice 10.4: a send held for review waits; approved, it leaves the
/// outbox (the message comes pushed); rejected, it stays with why until
/// discarded.
#[test]
fn a_held_send_waits_for_its_review() {
    let (mut s, _) = opened(&Channel {
        name: "general",
        last: 0,
    });
    let options = SendOptions::reply_to(mid("m0"));
    let local = s.asked_send_with(Some(7), ch("general"), "hm".into(), options, me(), 5);
    let held_id = id("held");
    s.replied(
        7,
        &reply(MessagingReply::MessageHeld {
            id: held_id,
            created_at_ms: 6,
        }),
    );
    let o = s.outgoing_message(local).unwrap();
    assert_eq!(
        (&o.delivery, o.options.reply_to),
        (&Delivery::Held(held_id), Some(mid("m0")))
    );
    assert!(!s.sending_to(ch("general")) && s.take_failed().is_empty());
    let decided = |status| HeldMessage {
        id: held_id,
        workspace: id("w"),
        channel: ch("general"),
        author: me(),
        text: Some("hm".into()),
        reply_to: None,
        matched: "hm".into(),
        status,
        held_at_ms: 6,
        decided_by: Some(person("mod")),
        decided_at_ms: Some(8),
        reason: "Not here".into(),
        message: None,
    };
    s.pushed(&Push::HeldMessageUpdated(Box::new(decided(
        HeldStatus::Rejected,
    ))));
    assert_eq!(
        s.outgoing_message(local).map(|o| o.delivery.clone()),
        Some(Delivery::Rejected("Not here".into()))
    );
    assert!(s.discard(local));

    let local = s.asked_send(9, ch("general"), "ok".into(), me(), 5);
    s.replied(
        9,
        &reply(MessagingReply::MessageHeld {
            id: held_id,
            created_at_ms: 6,
        }),
    );
    s.pushed(&Push::HeldMessageUpdated(Box::new(decided(
        HeldStatus::Approved,
    ))));
    assert!(s.outgoing_message(local).is_none());
}

/// Slice 10.4: the answer says when the channel takes your next message;
/// a refusal as too soon says how long to wait.
#[test]
fn slow_mode_counts_down_from_the_server_s_word() {
    let (mut s, _) = opened(&Channel {
        name: "general",
        last: 0,
    });
    let t = Moment::ZERO;
    s.asked_send(7, ch("general"), "one".into(), me(), 5);
    let answer = reply(MessagingReply::MessageSent {
        id: mid("m1"),
        seq: 1,
        created_at_ms: 1_000,
        channel: ch("general"),
        next_post_at_ms: Some(31_000),
    });
    s.slow_mode(7, &answer, t);
    s.replied(7, &answer);
    assert_eq!(
        s.slow_mode_remaining(ch("general"), t + Duration::from_secs(10)),
        Some(Duration::from_secs(20))
    );
    assert_eq!(
        s.slow_mode_remaining(ch("general"), t + Duration::from_secs(30)),
        None
    );
    s.asked_send(8, ch("general"), "two".into(), me(), 5);
    let refused = Err(BackendError::Api(
        ApiError::new(ErrorCode::RateLimited, limits::SLOWED)
            .with_retry_after(Duration::from_secs(12)),
    ));
    let later = t + Duration::from_secs(40);
    s.slow_mode(8, &refused, later);
    assert_eq!(
        s.slow_mode_remaining(ch("general"), later),
        Some(Duration::from_secs(12))
    );
}

/// Slice 2.4: a resync brings an open channel's new and changed messages
/// and its head; one too far behind for deltas catches up by pages after
/// its run, and a failed one catches every window up so.
#[test]
fn a_resync_catches_up_with_what_changed() {
    let (mut s, mut next) = opened(&Channel {
        name: "general",
        last: 2,
    });
    assert_eq!(
        s.resync_cursors(),
        [ChannelCursor {
            channel: ch("general"),
            last_seq: 2,
            open: true,
        }]
    );
    let mut edited = message("general", "m1", 1);
    edited.kind = MessageKind::Text("edited".into());
    let head = ChannelHead {
        workspace_id: None,
        channel_id: ch("general"),
        last_seq: 6,
        last_message_seq: 5,
        last_message_id: Some(mid("m5")),
        last_message_at_ms: 1,
        pin_count: 0,
    };
    let deltas = |reload| ChannelDeltas {
        channels: vec![ChannelDelta {
            head: ChannelHead {
                last_seq: if reload { 300 } else { 6 },
                ..head.clone()
            },
            messages: if reload {
                Vec::new()
            } else {
                vec![message("general", "m5", 5)]
            },
            reload,
            quoted: Vec::new(),
            updated: if reload {
                Vec::new()
            } else {
                vec![edited.clone()]
            },
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    };
    s.asked_resync(9);
    s.replied(9, &reply(MessagingReply::Deltas(deltas(false))));
    assert_eq!(seqs(&s, "general"), [1, 2, 5]);
    assert_eq!(s.get(ch("general"))[0].text(), Some("edited"));
    assert_eq!(s.head(ch("general")).map(|h| h.last_seq), Some(6));
    assert!(
        send(&mut s, &mut next).is_empty(),
        "the run reaches the head"
    );

    s.asked_resync(10);
    s.replied(10, &reply(MessagingReply::Deltas(deltas(true))));
    let asked: Vec<_> = send(&mut s, &mut next)
        .into_iter()
        .map(|(_, a)| a)
        .collect();
    assert_eq!(asked, [HistoryAnchor::After(6)]);
}

#[test]
fn a_failed_resync_catches_up_by_pages() {
    let (mut s, mut next) = opened(&Channel {
        name: "general",
        last: 2,
    });
    s.asked_resync(9);
    s.replied(9, &Err(BackendError::NotUnderstood));
    let asked: Vec<_> = send(&mut s, &mut next)
        .into_iter()
        .map(|(_, a)| a)
        .collect();
    assert_eq!(asked, [HistoryAnchor::After(2)]);
}

/// C23: the heads of conversations not known yet are asked for from
/// nothing, heads only, at most a request's worth at a time; not again
/// while on their way; failed, they may be asked again.
#[test]
fn heads_not_known_are_asked_for() {
    let head = |name: &str, seq: u64| ChannelHead {
        workspace_id: None,
        channel_id: ch(name),
        last_seq: seq,
        last_message_seq: seq,
        last_message_id: None,
        last_message_at_ms: 1,
        pin_count: 0,
    };
    let cursor = |name: &str| ChannelCursor {
        channel: ch(name),
        last_seq: 0,
        open: false,
    };
    let mut s = Messages::default();
    s.pushed(&Push::ChannelHeadAdvanced(head("known", 3)));
    s.take_heads();
    let mut both = vec![cursor("a"), cursor("b")];
    both.sort_by_key(|c| c.channel);
    let asked = s.missing_heads([ch("known"), ch("a"), ch("b"), ch("a")]);
    assert_eq!(asked, [both.clone()]);
    s.asked_heads(7, &both);
    assert!(
        s.missing_heads([ch("a"), ch("b")]).is_empty(),
        "on their way"
    );
    s.replied(7, &Err(BackendError::NotUnderstood));
    assert_eq!(s.missing_heads([ch("a"), ch("b")]), [both.clone()]);

    s.asked_heads(8, &both);
    let deltas = ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head("a", 4),
            messages: Vec::new(),
            reload: false,
            quoted: Vec::new(),
            updated: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        }],
        refused: Vec::new(),
        saved: Vec::new(),
    };
    s.replied(8, &reply(MessagingReply::Deltas(deltas)));
    assert_eq!(s.head(ch("a")).map(|h| h.last_message_seq), Some(4));
    assert_eq!(s.take_heads().into_iter().collect::<Vec<_>>(), [ch("a")]);
    assert_eq!(s.missing_heads([ch("a"), ch("b")]), [vec![cursor("b")]]);

    let many = (0..=limits::DELTAS_CURSORS_MAX).map(|n| ch(&format!("c{n}")));
    let sizes: Vec<usize> = s.missing_heads(many).iter().map(Vec::len).collect();
    assert_eq!(sizes, [limits::DELTAS_CURSORS_MAX, 1]);
}

/// F-S3 (3): the people a message mentions are wanted with its author, so a mention of someone
/// who never wrote in the loaded history is named, not "@Someone".
#[test]
fn the_people_a_message_mentions_are_wanted_with_its_author() {
    let (mut s, _) = opened(&Channel {
        name: "general",
        last: 2,
    });
    s.take_authors();
    let mut pinged = message("general", "m3", 3);
    pinged.mentions.people = vec![person("mei")];
    s.pushed(&Push::MessagePosted(Box::new(pinged), None));
    assert_eq!(
        s.take_authors().into_iter().collect::<Vec<_>>(),
        [person("author-0"), person("mei")]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    );
}

#[test]
fn an_edit_that_mentions_someone_new_wants_their_name() {
    let (mut s, _) = opened(&Channel {
        name: "general",
        last: 2,
    });
    s.take_authors();
    let mut edited = message("general", "m2", 2);
    edited.mentions.people = vec![person("mei")];
    s.pushed(&Push::MessageEdited(Box::new(edited)));
    assert!(s.take_authors().contains(&person("mei")));

    // A message not loaded here: nobody new is wanted for it.
    let mut elsewhere = message("general", "m99", 99);
    elsewhere.mentions.people = vec![person("lars")];
    s.pushed(&Push::MessageEdited(Box::new(elsewhere)));
    assert!(s.take_authors().is_empty());
}
