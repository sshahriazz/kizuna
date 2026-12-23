//! The thread tests' world: Mei and Lars, the threads Ada follows ("plan" with new replies,
//! "lunch" read) under #general in "acme", as the server answers them, the replies of "plan",
//! and the keys that reach the cards (`tests/threads.rs`, `tests/threads_open.rs`).

#![allow(dead_code)] // each test binary uses its own part of this

use gpui::{Entity, VisualTestContext};
use kizuna_client_core::backend::{Body, FollowedThread, FollowedThreads, LastMessage, Thread};
use kizuna_session::{
    ChatMessage, Command, ConversationCommand, ConversationReply, Event, History, MessageKind,
    MessagingCommand, MessagingReply, PersonId, Profile, Push, Reply, Session,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::focus;

use crate::support::world::id;
use crate::support::{NOW_MS, TestServer, poke};

pub const MINUTE: i64 = 60_000;

pub fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

/// Whether any node's name `matches`.
pub fn labelled(tree: &Snapshot, matches: impl Fn(&str) -> bool) -> bool {
    tree.root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref().is_some_and(&matches))
}

pub fn mei() -> PersonId {
    id("mei")
}

pub fn lars() -> PersonId {
    id("lars")
}

/// Thread `name` under a message of #general in "acme".
pub fn thread(name: &str) -> Thread {
    Thread {
        id: id(name),
        channel: id("general"),
        root: Some(id(&format!("root-{name}"))),
        workspace: Some(id("acme")),
        created_by: Some(mei()),
        created_at_ms: 1,
        following: true,
    }
}

/// `name`'s inbox row: Mei's root saying `text`, `replies` by Lars and Mei, the last `ago_min`
/// minutes ago; unread if `unread`.
pub fn row(name: &str, text: &str, replies: u32, ago_min: i64, unread: bool) -> FollowedThread {
    let at = NOW_MS - ago_min * MINUTE;
    let seq = u64::from(replies);
    FollowedThread {
        thread: thread(name),
        reply_count: replies,
        last_reply_at_ms: at,
        recent_authors: vec![lars(), mei()],
        last_message_seq: seq,
        last_read_seq: if unread { 0 } else { seq },
        unread,
        activity_ms: at,
        root: Some(LastMessage {
            id: id(&format!("root-{name}")),
            author: mei(),
            text: text.into(),
            created_at_ms: NOW_MS - 120 * MINUTE,
            unreadable: false,
        }),
    }
}

/// The first card's key (its roving focus is named after it).
pub const PLAN: &str = "#general, Mei Chen: Shall we move the launch to Friday?";

/// Who Mei and Lars are.
pub fn people(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    for profile in [
        Profile::new(mei(), "mei", "Mei Chen"),
        Profile::new(lars(), "lars", "Lars"),
    ] {
        server.say(Event::Pushed(Push::ProfileUpdated(profile)));
    }
    poke(session, cx);
}

/// ⌘⇧A, then the server answers the inbox's first page: "plan" with new replies, "lunch"
/// read. Takes no snapshot (one turns the tree on, and every frame after it redraws all).
pub fn open_inbox(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("secondary-shift-a");
    cx.run_until_parked();
    answer_inbox(server, session, cx);
}

/// The server answers the inbox's first page.
pub fn answer_inbox(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchFollowedThreads(_))
            )
        })
        .expect("the inbox asked for its threads");
    let page = FollowedThreads {
        threads: vec![
            row("plan", "Shall we move the launch to Friday?", 2, 3, true),
            row("lunch", "Lunch at noon?", 1, 90, false),
        ],
        more: false,
        unread_count: 1,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::FollowedThreads(
            page,
        ))),
    ));
    poke(session, cx);
}

/// The thread "plan"'s replies, when its panel asked for them.
pub fn answer_replies(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == id("plan")
            )
        })
        .expect("the thread asked for its replies");
    let reply = |name: &str, seq: u64, author: PersonId, words: &str, ago: i64| {
        let kind = MessageKind::Text(Body::plain(words));
        ChatMessage::new(
            id("plan"),
            id(name),
            seq,
            author,
            kind,
            NOW_MS - ago * MINUTE,
        )
    };
    let history = History {
        messages: vec![
            reply("r1", 1, lars(), "Friday works for me.", 10),
            reply("r2", 2, mei(), "Friday it is.", 3),
        ],
        more_before: false,
        more_after: false,
        last_seq: 2,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(session, cx);
}

/// Tab from the main pane's start until a card has focus.
pub fn into_the_cards(cx: &mut VisualTestContext) {
    for _ in 0..10 {
        // A card (the rail's tiles are options too, named without a `#`).
        if focused(cx).is_some_and(|f| f.starts_with("option:#")) {
            return;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    panic!("Tab never reached the cards: {:?}", focused(cx));
}

/// The threads inbox (⌘⇧A) answered, then F6 to the main pane and Enter on "plan": its
/// panel opens and its replies come.
pub fn open_plan(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    open_inbox(server, session, cx);
    for _ in 0..3 {
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    into_the_cards(cx);
    crate::support::activate(cx, "enter");
    answer_replies(server, session, cx);
}
