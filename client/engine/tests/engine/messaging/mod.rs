//! Messaging (C22), scripted: changes to messages, sends with options and
//! slow mode, resync, and each check the contract has. Each intent sends
//! the command spelled out here; each answer and push marks exactly the
//! topics whose state it changed. The lists kept (pins, saved, scheduled,
//! drafts, held, typing) are `kept`'s.

use kizuna_client_core::backend::messaging::limits;
use kizuna_client_core::backend::{
    BackendError, ChannelCursor, ChannelDelta, ChannelDeltas, DraftChange, History,
    MessagingCommand, MessagingReply, NewPost, Push, ReactionCount, Refusal, Reply, SavedChange,
    SearchQuery, SendOptions, messages,
};
use kizuna_client_engine::{Intent, MessagingIntent, Notice, Outcome, Topic};

use crate::support::*;

mod bodies;
mod formatted;
mod kept;
mod reconnect;
mod resume;
mod single;
mod slow_mode;

fn messaging(intent: MessagingIntent) -> Intent {
    Intent::Messaging(intent)
}

fn answer(r: MessagingReply) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(r))
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

/// Signed in, #general open with its messages 1 to 3 loaded.
fn opened() -> (Engine, Script) {
    let (mut e, script) = signed_in();
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(1),
    );
    e.poll(at(1));
    let page = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })).then_some(id)
        })
        .unwrap();
    let history = History {
        messages: (1..=3)
            .map(|seq| message("general", seq, id("mei")))
            .collect(),
        more_before: false,
        more_after: false,
        last_seq: 3,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    script.say(Event::Reply(page, answer(MessagingReply::History(history))));
    e.poll(at(1));
    script.take_sent();
    (e, script)
}

#[test]
fn changes_are_checked_sent_and_applied_when_answered() {
    let (mut e, script) = opened();
    let (general, m2) = (ch("general"), id("general-2"));
    let edit = |text: &str| {
        messaging(MessagingIntent::Edit {
            channel: general,
            message: m2,
            text: text.into(),
            formatted: None,
        })
    };
    let react = |emoji: &str| {
        messaging(MessagingIntent::React {
            channel: general,
            message: m2,
            emoji: emoji.into(),
            add: true,
        })
    };
    assert_eq!(
        e.handle(edit(" "), at(2)),
        Outcome::Refused(Refusal::Invalid(messages::EMPTY_BODY.into()))
    );
    assert_eq!(
        e.handle(react("no way"), at(2)),
        Outcome::Refused(Refusal::Invalid(limits::NOT_AN_EMOJI.into()))
    );
    assert!(script.take_sent().is_empty(), "nothing went");

    let Outcome::Sent(edited) = e.handle(edit(" better "), at(2)) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::EditMessage {
            channel: general,
            message: m2,
            text: "better".into(),
            formatted: None,
        })
    );
    assert_eq!(e.poll(at(2)).topics, [Topic::Outbox]);
    script.say(Event::Reply(
        edited,
        answer(MessagingReply::Edited {
            changed: true,
            seq: 4,
            edited_at_ms: 9,
        }),
    ));
    assert_eq!(
        e.poll(at(3)).topics,
        [Topic::Outbox, Topic::Messages(general)]
    );
    let m = &e.messages().get(general)[1];
    assert_eq!((m.text(), m.edited_at_ms), (Some("better"), Some(9)));

    let Outcome::Sent(reacted) = e.handle(react("👍"), at(3)) else {
        panic!("sent")
    };
    script.take_sent();
    script.say(Event::Reply(
        reacted,
        answer(MessagingReply::Reacted {
            changed: true,
            seq: 5,
            count: 2,
        }),
    ));
    e.poll(at(4));
    assert_eq!(
        e.messages().get(general)[1].reactions,
        [ReactionCount {
            emoji: "👍".into(),
            count: 2,
            me: true
        }]
    );
    // Mei's next message follows on: the changes' seqs left no gap.
    script.say(Event::Pushed(Push::MessagePosted(
        Box::new(message("general", 6, id("mei"))),
        None,
    )));
    e.poll(at(5));
    let pages = script
        .take_sent()
        .into_iter()
        .filter(|(_, c)| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .count();
    assert_eq!(pages, 0, "no page for a gap");
    let seqs: Vec<u64> = e.messages().get(general).iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 6]);
}

#[test]
fn sends_carry_their_options_and_slow_mode_counts_down() {
    let (mut e, script) = opened();
    let general = ch("general");
    let send = |options| {
        messaging(MessagingIntent::Send {
            workspace: Some(id("team")),
            channel: general,
            text: "hi".into(),
            options,
            written_at_ms: 5,
        })
    };
    let untitled = SendOptions {
        new_post: Some(NewPost {
            title: " ".into(),
            tags: Vec::new(),
        }),
        ..SendOptions::default()
    };
    assert!(matches!(
        e.handle(send(untitled), at(2)),
        Outcome::Refused(Refusal::Invalid(_))
    ));
    assert!(script.take_sent().is_empty(), "nothing went");

    let reply = SendOptions::reply_to(id("general-1"));
    let Outcome::Posted(local) = e.handle(send(reply.clone()), at(2)) else {
        panic!("posted")
    };
    let (sent, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Messaging(MessagingCommand::SendMessage {
            channel: general,
            text: "hi".into(),
            options: reply,
        })
    );
    script.say(Event::Reply(
        sent,
        answer(MessagingReply::MessageSent {
            id: id("general-4"),
            seq: 4,
            created_at_ms: 1_000,
            channel: general,
            next_post_at_ms: Some(31_000),
        }),
    ));
    let update = e.poll(at(3));
    assert!(update.topics.contains(&Topic::Messages(general)));
    assert!(update.notices.contains(&Notice::Sent {
        channel: general,
        local,
        id: id("general-4"),
    }));
    assert_eq!(e.messages().get(general)[3].reply_to, Some(id("general-1")));
    assert_eq!(
        e.messages().slow_mode_remaining(general, at(3)),
        Some(Duration::from_secs(30)),
        "the server's word, from now"
    );
}

#[test]
fn a_resync_asks_from_where_each_channel_is() {
    let (mut fresh, _) = signed_in();
    assert_eq!(
        fresh.handle(messaging(MessagingIntent::Resync), at(1)),
        Outcome::Unchanged,
        "nothing known"
    );
    let (mut e, script) = opened();
    let general = ch("general");
    let Outcome::Sent(resync) = e.handle(messaging(MessagingIntent::Resync), at(2)) else {
        panic!("sent")
    };
    assert_eq!(
        sent_one(&script).1,
        Command::Messaging(MessagingCommand::FetchChannelDeltas {
            cursors: vec![ChannelCursor {
                channel: general,
                last_seq: 3,
                open: true,
            }],
        })
    );
    let deltas = ChannelDeltas {
        channels: vec![ChannelDelta {
            head: head("general", 4),
            messages: vec![message("general", 4, id("mei"))],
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
    script.say(Event::Reply(resync, answer(MessagingReply::Deltas(deltas))));
    let topics = e.poll(at(3)).topics;
    assert!(
        topics.contains(&Topic::Messages(general)) && topics.contains(&Topic::Head(general)),
        "{topics:?}"
    );
    assert_eq!(e.messages().get(general).len(), 4);
}

#[test]
fn keeping_is_checked_by_the_contract_s_rules() {
    const NOW: i64 = 1_800_000_000_000;
    let (mut e, script) = signed_in();
    let general = ch("general");
    let cases = [
        (
            MessagingIntent::Schedule {
                channel: general,
                text: "later".into(),
                formatted: None,
                send_at_ms: NOW,
                now_ms: NOW,
            },
            limits::BAD_SEND_AT,
        ),
        (
            MessagingIntent::Reschedule {
                id: id("later"),
                send_at_ms: NOW,
                now_ms: NOW,
            },
            limits::BAD_SEND_AT,
        ),
        (
            MessagingIntent::SetSaved {
                change: SavedChange {
                    channel: general,
                    message: id("m"),
                    saved: true,
                    remind_at_ms: Some(0),
                    done: false,
                },
                now_ms: NOW,
            },
            limits::BAD_REMIND_AT,
        ),
        (
            MessagingIntent::UpdateDraft {
                change: DraftChange {
                    channel: general,
                    update: Vec::new(),
                    replaces_seq: 0,
                    clear: false,
                },
            },
            limits::MALFORMED,
        ),
        (
            MessagingIntent::Search {
                query: SearchQuery {
                    query: "  ".into(),
                    workspace: None,
                    limit: 0,
                    cursor: String::new(),
                },
            },
            limits::NOTHING_TO_FIND,
        ),
    ];
    for (intent, why) in cases {
        assert_eq!(
            e.handle(messaging(intent), at(1)),
            Outcome::Refused(Refusal::Invalid(why.into()))
        );
    }
    assert!(script.take_sent().is_empty(), "nothing went");
}
