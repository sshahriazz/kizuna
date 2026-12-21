//! What screen readers hear for each kind of row (docs/04 §11.3): every
//! item whole on its own, author, time, content, edited, state, reactions
//! and thread.

use kizuna_client_core::backend::body::{Builder, Line};
use kizuna_client_core::backend::{
    AccessReply, BackendError, ChannelPermissions, EffectivePermissions, Mentions, MessageKind,
    ReactionCount, RulesScreening,
};
use kizuna_client_engine::AccessIntent;

use super::*;
use crate::body::{Marks, Mention};
use crate::channel::{AddReaction, ChannelRow, RowKey, SystemEvent, SystemPart};

/// The label of the row known by `key`.
fn label(chat: &Chat, key: RowKey) -> String {
    let at = chat.at(key);
    chat.rows()[at].a11y_label().to_owned()
}

#[test]
fn a_message_says_its_author_time_and_words_continuation_too() {
    let t = MIDNIGHT_MS + 13 * HOUR;
    let chat = Chat::with(vec![
        msg(1, mei(), t, "Hello\n\nthe deploy is green"),
        msg(2, mei(), t + 2 * MINUTE, "again"),
    ]);
    assert_eq!(
        label(&chat, RowKey::Message(mid(1))),
        "Mei Chen, 13:00, Hello the deploy is green"
    );
    assert_eq!(
        label(&chat, RowKey::Message(mid(2))),
        "Mei Chen, 13:02, again"
    );
    assert_eq!(chat.view.model().a11y_label, "Messages");
}

#[test]
fn a_full_message_says_its_reply_edit_ping_reactions_and_thread() {
    let t = MIDNIGHT_MS + 13 * HOUR;
    // "@Ada sure ||secret||", the last word a spoiler.
    let mut body = Builder::new();
    body.line(Line::Paragraph);
    body.mention(Mention::Person(ada()));
    body.text(" sure ", &Marks::default());
    let hidden = Marks {
        spoiler: true,
        ..Marks::default()
    };
    body.text("secret", &hidden);
    let body = body.body(format!("<@{}> sure ||secret||", ada()));
    let mut reply = event(2, sam(), t + 5 * MINUTE, MessageKind::Text(body));
    reply.reply_to = Some(mid(1));
    reply.edited_at_ms = Some(t + 6 * MINUTE);
    reply.mentions = Mentions {
        people: vec![ada()],
        ..Mentions::default()
    };
    reply.reactions = vec![
        ReactionCount {
            emoji: "🎉".into(),
            count: 1_204,
            me: true,
        },
        ReactionCount {
            emoji: "❤️".into(),
            count: 4,
            me: false,
        },
    ];
    let mut chat = Chat::new();
    chat.page_with(
        vec![msg(1, mei(), t, "the deploy is green"), reply],
        false,
        vec![thread(2, 3, NOW_MS - 2 * HOUR, vec![mei(), sam()])],
    );
    chat.refresh();
    assert_eq!(
        label(&chat, RowKey::Message(mid(2))),
        "Sam Okafor, 13:05, replying to Mei Chen: the deploy is green, @Ada sure (spoiler), \
         edited, mentions you, 2 reactions: 🎉 1,204, you reacted; ❤️ 4, \
         3 replies, last reply 2 hours ago"
    );
    let row = chat.row(RowKey::Message(mid(2)));
    assert!(row.mentions_you && row.mentions[0].you);
    assert_eq!(row.mentions[0].words, "@Ada");
    let reactions = row.reactions.as_ref().unwrap();
    assert_eq!(reactions.add, AddReaction::Offered);
    assert_eq!(reactions.a11y_label, "Reactions");
    let thread = row.thread.as_ref().unwrap();
    assert_eq!(
        (thread.count_label.as_str(), thread.last_label.as_str()),
        ("3 replies", "Last reply 2 h ago")
    );
    assert_eq!(thread.faces.len(), 2);
    assert_eq!(row.edited.as_ref().unwrap().label, "(edited)");
    let quote = row.reply.as_ref().unwrap();
    assert_eq!(
        quote.a11y_label,
        "Replying to Mei Chen: the deploy is green"
    );
}

#[test]
fn a_tombstone_and_a_reply_to_one() {
    let t = MIDNIGHT_MS + 13 * HOUR;
    let mut reply = msg(2, sam(), t + MINUTE, "what was it?");
    reply.reply_to = Some(mid(1));
    let chat = Chat::with(vec![event(1, mei(), t, MessageKind::Deleted), reply]);
    assert_eq!(
        label(&chat, RowKey::Message(mid(1))),
        "Mei Chen, 13:00, Message deleted"
    );
    let quote = chat.row(RowKey::Message(mid(2))).reply.clone().unwrap();
    assert!(quote.gone && quote.author.is_none());
    assert_eq!(quote.text, "Original message deleted");
    assert_eq!(
        label(&chat, RowKey::Message(mid(2))),
        "Sam Okafor, 13:01, replying: Original message deleted, what was it?"
    );
}

#[test]
fn yours_on_their_way_say_where_they_are() {
    let mut chat = Chat::with(Vec::new());
    let (local, command) = chat.send("hello");
    chat.refresh();
    assert_eq!(
        label(&chat, RowKey::Local(local)),
        "Ada, 15:00, hello, sending"
    );
    chat.reply(command, Err(BackendError::NotUnderstood));
    chat.refresh();
    assert_eq!(
        label(&chat, RowKey::Local(local)),
        "Ada, 15:00, hello, couldn't send"
    );
}

#[test]
fn system_messages_say_what_happened() {
    let t = MIDNIGHT_MS + 10 * HOUR + 40 * MINUTE;
    let mut chat = Chat::with(vec![
        event(1, sam(), t, MessageKind::Joined),
        event(
            2,
            mei(),
            t + MINUTE,
            MessageKind::Pinned { message: mid(1) },
        ),
    ]);
    assert_eq!(
        label(&chat, RowKey::Message(mid(1))),
        "Sam Okafor joined, 10:40"
    );
    assert_eq!(
        label(&chat, RowKey::Message(mid(2))),
        "Mei Chen pinned a message, 10:41"
    );
    let ChannelRow::System(pinned) = &chat.rows()[chat.at(RowKey::Message(mid(2)))] else {
        panic!("a system row")
    };
    assert_eq!(pinned.event, SystemEvent::Pinned { message: mid(1) });
    assert!(matches!(&pinned.parts[2], SystemPart::Link { message, .. } if *message == mid(1)));

    chat.named();
    chat.refresh();
    assert_eq!(
        label(&chat, RowKey::Message(mid(1))),
        "Sam Okafor joined #general, 10:40"
    );
    assert_eq!(chat.view.model().a11y_label, "Messages in #general");
}

#[test]
fn dividers_and_the_top_say_their_words() {
    let mut chat = Chat::new();
    chat.read_to(1, 2);
    chat.page(
        vec![
            msg(1, mei(), MIDNIGHT_MS - HOUR, "yesterday"),
            msg(2, mei(), NOW_MS - HOUR, "today"),
        ],
        false,
    );
    chat.refresh();
    let labels: Vec<&str> = chat.rows().iter().map(ChannelRow::a11y_label).collect();
    assert_eq!(
        labels,
        [
            "This is the start of this conversation.",
            "Yesterday",
            "Mei Chen, Yesterday 23:00, yesterday",
            "Today",
            "New messages",
            "Mei Chen, 14:00, today",
        ]
    );
}

#[test]
fn reactions_say_their_counts_and_the_add_chip_stops_at_twenty() {
    let mut m = msg(1, mei(), NOW_MS - HOUR, "hi");
    m.reactions = vec![
        ReactionCount {
            emoji: "👀".into(),
            count: 2,
            me: true,
        },
        ReactionCount {
            emoji: "🎉".into(),
            count: 1,
            me: false,
        },
    ];
    let chat = Chat::with(vec![m]);
    let reactions = chat.row(RowKey::Message(mid(1))).reactions.clone().unwrap();
    assert!(
        reactions.chips.iter().all(|c| c.toggles),
        "allowed until known"
    );
    assert_eq!(reactions.summary, "2 reactions: 👀 2, you reacted; 🎉 1");

    let mut full = msg(1, mei(), NOW_MS - HOUR, "hi");
    full.reactions = (0..20)
        .map(|n| ReactionCount {
            emoji: format!("e{n}"),
            count: 1,
            me: false,
        })
        .collect();
    let chat = Chat::with(vec![full]);
    let reactions = chat.row(RowKey::Message(mid(1))).reactions.clone().unwrap();
    assert_eq!(
        reactions.add,
        AddReaction::Full {
            why: "A message can have up to 20 different reactions.".into()
        }
    );
}

#[test]
fn where_you_cant_react_only_your_own_chip_toggles() {
    let mut m = msg(1, mei(), NOW_MS - HOUR, "hi");
    m.reactions = vec![
        ReactionCount {
            emoji: "👀".into(),
            count: 2,
            me: true,
        },
        ReactionCount {
            emoji: "🎉".into(),
            count: 1,
            me: false,
        },
    ];
    let mut chat = Chat::with(vec![m]);
    chat.handle(Intent::Access(AccessIntent::FetchPermissions {
        workspace: ws(),
    }));
    let asked = chat.script.last(|c| matches!(c, Command::Access(_)));
    let permissions = EffectivePermissions {
        workspace: ws(),
        owner: false,
        my_position: 0,
        capabilities: Vec::new(),
        denied: Vec::new(),
        channels: vec![ChannelPermissions {
            channel: general(),
            allowed: vec!["view".into(), "post".into()],
            denied: Vec::new(),
        }],
    };
    chat.reply(
        asked,
        Ok(Reply::Access(AccessReply::Permissions(permissions))),
    );
    chat.args.workspace = Some(ws());
    chat.refresh();
    let reactions = chat.row(RowKey::Message(mid(1))).reactions.clone().unwrap();
    assert_eq!(reactions.add, AddReaction::NotAllowed);
    let toggles: Vec<bool> = reactions.chips.iter().map(|c| c.toggles).collect();
    assert_eq!(toggles, [true, false]);
}

#[test]
fn a_newcomer_who_hasnt_agreed_to_the_rules_is_offered_no_reaction() {
    let mut m = msg(1, mei(), NOW_MS - HOUR, "hi");
    m.reactions = vec![ReactionCount {
        emoji: "🎉".into(),
        count: 1,
        me: false,
    }];
    let mut chat = Chat::with(vec![m]);
    chat.args.workspace = Some(ws());
    chat.refresh();
    let offered = chat.row(RowKey::Message(mid(1))).reactions.clone().unwrap();
    assert_ne!(offered.add, AddReaction::NotAllowed, "not known: offered");
    chat.handle(Intent::Access(AccessIntent::FetchRulesScreening {
        workspace: ws(),
    }));
    let asked = chat.script.last(|c| matches!(c, Command::Access(_)));
    let screening = RulesScreening {
        workspace: ws(),
        enabled: true,
        rules_channel: None,
        awaiting: true,
        agreed_at_ms: None,
    };
    chat.reply(asked, Ok(Reply::Access(AccessReply::Screening(screening))));
    chat.refresh();
    let reactions = chat.row(RowKey::Message(mid(1))).reactions.clone().unwrap();
    assert_eq!(
        reactions.add,
        AddReaction::NotAllowed,
        "G26: the server refuses"
    );
    let toggles: Vec<bool> = reactions.chips.iter().map(|c| c.toggles).collect();
    assert_eq!(toggles, [false]);
}
