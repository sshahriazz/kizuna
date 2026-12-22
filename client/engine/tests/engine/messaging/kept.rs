//! The lists messaging keeps (C22), scripted: pins panels, saved and
//! scheduled messages, drafts and held messages fetched once asked for,
//! again when something new comes and on every signed-in connection not
//! resumed, forgotten on signing out; who is typing, until their signal
//! ends.

use kizuna_client_core::backend::{
    DraftChange, DraftPushed, HeldQuery, Pin, PinChange, SavedQuery, Typing,
};
use kizuna_client_store::{SavedMark, TypingLine};

use super::*;

fn fetch_pins(channel: ChannelId) -> Command {
    Command::Messaging(MessagingCommand::FetchPins { channel })
}

#[test]
fn pins_are_fetched_kept_fetched_again_and_forgotten() {
    let (mut e, script) = signed_in();
    let general = ch("general");
    let Outcome::Sent(fetch) = e.handle(
        messaging(MessagingIntent::FetchPins { channel: general }),
        at(1),
    ) else {
        panic!("sent")
    };
    assert_eq!(sent_one(&script).1, fetch_pins(general));
    assert_eq!(
        e.poll(at(1)).topics,
        [Topic::Outbox, Topic::Pins(general)],
        "loading"
    );
    let pin = Pin {
        message: message("general", 1, ada()),
        pinned_by: Some(ada()),
        pinned_at_ms: 1,
    };
    script.say(Event::Reply(fetch, answer(MessagingReply::Pins(vec![pin]))));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Pins(general)]);
    assert_eq!(e.pins().get(general).len(), 1);

    // A pin the panel hasn't got: fetched again.
    script.say(Event::Pushed(Push::MessagePinned(PinChange {
        channel: general,
        message: id("general-2"),
        person: id("mei"),
        pin_count: 2,
        seq: 3,
    })));
    e.poll(at(3));
    assert_eq!(sent_one(&script).1, fetch_pins(general));

    // A reconnect: again; signing out forgets it.
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(4));
    assert!(
        script
            .take_sent()
            .iter()
            .any(|(_, c)| *c == fetch_pins(general))
    );
    e.handle(Intent::SignOut, at(5));
    let topics = e.poll(at(5)).topics;
    assert!(topics.contains(&Topic::Pins(general)), "{topics:?}");
    assert!(e.pins().get(general).is_empty());
}

#[test]
fn lists_asked_for_are_fetched_again_on_every_connection() {
    let (mut e, script) = signed_in();
    let team = id("team");
    let asked = || {
        [
            MessagingCommand::FetchSaved(SavedQuery::default()),
            MessagingCommand::FetchScheduled,
            MessagingCommand::FetchDrafts,
            MessagingCommand::FetchHeldMessages(HeldQuery {
                workspace: team,
                after: None,
                limit: 0,
            }),
        ]
        .map(Command::Messaging)
    };
    for intent in [
        MessagingIntent::FetchSaved { done: false },
        MessagingIntent::FetchScheduled,
        MessagingIntent::FetchDrafts,
        MessagingIntent::FetchHeld { workspace: team },
    ] {
        assert!(matches!(
            e.handle(messaging(intent), at(1)),
            Outcome::Sent(_)
        ));
    }
    let sent: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert_eq!(sent, asked());
    assert_eq!(
        e.poll(at(1)).topics,
        [
            Topic::Outbox,
            Topic::Saved,
            Topic::Scheduled,
            Topic::Held(team)
        ],
        "loading"
    );
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(2));
    let again: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    for command in asked() {
        assert!(again.contains(&command), "{command:?}");
    }
}

#[test]
fn a_draft_missing_updates_fetches_them() {
    let (mut e, script) = signed_in();
    let general = ch("general");
    let change = DraftChange {
        channel: general,
        update: vec![1],
        replaces_seq: 0,
        clear: false,
    };
    let Outcome::Sent(saved) = e.handle(
        messaging(MessagingIntent::UpdateDraft {
            change: change.clone(),
        }),
        at(1),
    ) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::UpdateDraft(change))
    );
    script.say(Event::Reply(
        saved,
        answer(MessagingReply::DraftSaved {
            seq: 1,
            compact: false,
        }),
    ));
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox, Topic::Drafts]);
    // Another device's update 3: update 2 is missing.
    script.say(Event::Pushed(Push::DraftUpdated(DraftPushed {
        channel: general,
        seq: 3,
        update: vec![3],
        replaces_seq: 0,
        cleared: false,
    })));
    e.poll(at(3));
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::FetchDraft {
            channel: general,
            after_seq: 1,
        })
    );
}

#[test]
fn typing_goes_now_and_then_and_others_typing_ends() {
    let (mut e, script) = signed_in();
    let general = ch("general");
    let typing = || messaging(MessagingIntent::Typing { channel: general });
    assert!(matches!(e.handle(typing(), at(1)), Outcome::Sent(_)));
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::StartTyping { channel: general })
    );
    assert_eq!(
        e.handle(typing(), at(1_000)),
        Outcome::Unchanged,
        "throttled"
    );
    e.poll(at(1_000));

    script.say(Event::Pushed(Push::TypingStarted(Typing {
        channel: general,
        person: id("mei"),
        expires_in: Duration::from_secs(6),
    })));
    let update = e.poll(at(2_000));
    assert_eq!(update.topics, [Topic::Typing(general)]);
    assert_eq!(
        e.typing_line(general, at(2_000)),
        Some(TypingLine::One(id("mei")))
    );
    assert!(update.next_wake.is_some_and(|w| w <= at(8_000)));
    assert_eq!(e.poll(at(8_000)).topics, [Topic::Typing(general)]);
    assert_eq!(e.typing_line(general, at(8_000)), None);
}

#[test]
fn typing_waits_for_nobody_offline() {
    let (mut e, script) = engine_in(
        Status::Offline,
        Mode::Live {
            account: Some(account()),
        },
    );
    assert_eq!(
        e.handle(
            messaging(MessagingIntent::Typing {
                channel: ch("general")
            }),
            at(1)
        ),
        Outcome::Unchanged
    );
    assert!(script.take_sent().is_empty());
}

/// G37: a page of history says which of its messages you saved, done ones
/// too ([`Topic::Saved`]), so the message menu can offer "Remove from
/// saved" instead of reopening a done one; another device's save keeps it.
#[test]
fn a_page_marks_the_messages_you_saved() {
    let (mut e, script) = signed_in();
    let general = ch("general");
    e.handle(Intent::OpenChannel { channel: general }, at(1));
    e.poll(at(1));
    let page = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })).then_some(id)
        })
        .expect("a page asked for");
    let done = kizuna_client_core::backend::SavedItem {
        channel: general,
        message: id("general-2"),
        remind_at_ms: None,
        reminded_at_ms: None,
        done_at_ms: Some(5),
        saved_at_ms: 4,
    };
    let history = History {
        messages: (1..=3).map(|seq| message("general", seq, ada())).collect(),
        last_seq: 3,
        saved: vec![done.clone()],
        ..History::default()
    };
    script.say(Event::Reply(page, answer(MessagingReply::History(history))));
    assert!(e.poll(at(2)).topics.contains(&Topic::Saved));
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Saved(&done));
    assert_eq!(e.saved().mark(id("general-1")), SavedMark::NotSaved);
    assert_eq!(e.saved().mark(id("general-9")), SavedMark::Unknown);

    // Saved on another device.
    script.say(Event::Pushed(Push::SavedUpdated(
        kizuna_client_core::backend::SavedUpdate {
            item: kizuna_client_core::backend::SavedItem {
                message: id("general-1"),
                done_at_ms: None,
                ..done
            },
            removed: false,
            reminder: false,
        },
    )));
    assert!(e.poll(at(3)).topics.contains(&Topic::Saved));
    assert!(e.saved().mark(id("general-1")).is_saved());
}
