//! #general with three messages for the message-action tests (batch 1a): Aiko's with a thread
//! and reactions, Mateo's, and yours; the list focused at a message; the thread opened with its
//! replies in (one of them yours).

#![allow(dead_code)]

use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, ReactionCount, ThreadSummary};
use kizuna_client_view::composer::Mode;
use kizuna_desktop::app_view::AppView;
use kizuna_feature_composer::ComposerView;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{
    ChatMessage, Command, Event, History, IdentityCommand, IdentityReply, MessageKind,
    MessagingCommand, MessagingReply, PersonId, Profile, Reply, Session,
};

use crate::support::world::{id, shell, shell_window};
use crate::support::{NOW_MS, TestServer, poke};

pub const MINUTE: i64 = 60_000;

/// Ada, the signed-in person (`support::signed_in`).
pub fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

pub fn message(name: &str, seq: u64, author: PersonId, words: &str, at_ms: i64) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain(words));
    ChatMessage::new(id("general"), id(name), seq, author, kind, at_ms)
}

/// #general: Aiko's message with a thread and two reactions (yours among the 👍), Mateo's
/// with none, and yours last.
pub fn history() -> History {
    let mut first = message(
        "m1",
        1,
        id("aiko"),
        "The new tokens are in.",
        NOW_MS - 30 * MINUTE,
    );
    first.reactions = vec![ReactionCount {
        emoji: "👍".into(),
        count: 2,
        me: true,
    }];
    first.thread = Some(id("thread"));
    let second = message(
        "m2",
        2,
        id("mateo"),
        "Who reviews them?",
        NOW_MS - 20 * MINUTE,
    );
    let mine = message("m3", 3, ada(), "I will.", NOW_MS - 10 * MINUTE);
    History {
        messages: vec![first, second, mine],
        more_before: false,
        more_after: false,
        last_seq: 3,
        quoted: Vec::new(),
        threads: vec![ThreadSummary {
            thread: id("thread"),
            channel: id("general"),
            root: id("m1"),
            reply_count: 1,
            last_reply_at_ms: NOW_MS - 25 * MINUTE,
            recent_authors: vec![id("mateo")],
            last_message_seq: 1,
        }],
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

pub fn profiles() -> Vec<Profile> {
    vec![
        Profile::new(ada(), "ada", "Ada"),
        Profile::new(id("aiko"), "aiko", "Aiko"),
        Profile::new(id("mateo"), "mateo", "Mateo"),
    ]
}

/// The server answers #general's first page and who its people are.
pub fn answer(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .expect("the open channel asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history()))),
    ));
    poke(session, cx);
    if let Some(asked) =
        server.sent(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
    {
        server.say(Event::Reply(
            asked,
            Ok(Reply::Identity(IdentityReply::Profiles(profiles()))),
        ));
        poke(session, cx);
    }
}

pub fn screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<ChannelScreen> {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).channel_screen(cx))
        .expect("a channel is open")
}

/// #general open with its page in, and the list focused at its newest message (yours); `up`
/// more presses move the keyboard's place up.
pub fn focused_at(
    up: usize,
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1400.0), gpui::px(1000.0)));
    answer(&server, &session, cx);
    let screen = screen(&view, cx);
    cx.update(|window, cx| {
        let list = screen.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.run_until_parked();
    for _ in 0..up {
        cx.simulate_keystrokes("up");
    }
    cx.run_until_parked();
    (view, server, session, cx)
}

pub fn composer_mode(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Mode {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).composer().read(cx).mode())
}

pub fn toolbar_shows(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds("message-toolbar").is_some()
}

/// Focus back on the main list.
pub fn focus_list(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    let screen = screen(view, cx);
    cx.update(|window, cx| {
        let list = screen.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.run_until_parked();
}

/// Where the main list drew the message `back` rows up from its newest (0: the newest).
pub fn row_at(
    view: &Entity<AppView>,
    back: usize,
    cx: &mut VisualTestContext,
) -> gpui::Bounds<gpui::Pixels> {
    let position = newest(view, cx) - back;
    let selector: &'static str = Box::leak(format!("row-{position}").into_boxed_str());
    cx.debug_bounds(selector).expect("the row is drawn")
}

/// The main list's newest row's position.
pub fn newest(view: &Entity<AppView>, cx: &mut VisualTestContext) -> usize {
    let screen = screen(view, cx);
    cx.update(|_, cx| screen.read(cx).list().read(cx).total() - 1)
}

/// Moves the pointer to `at` and lets the window draw.
pub fn point_at(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Clicks the element tests find by `selector`, then lets what it closed fade out.
pub fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(at.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    // A menu closed by it has faded out (its rows, still drawn, share their ids with the next).
    crate::support::wait(std::time::Duration::from_millis(500), cx);
}

/// The thread under Aiko's message, opened (T on it), with its replies in: Mateo's, then yours.
/// Returns its replies' screen.
pub fn open_thread(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    Entity<ChannelScreen>,
    &mut VisualTestContext,
) {
    open_thread_with(2, cx)
}

/// The same with `replies` of its replies in: Mateo's "I can.", yours "Thanks!", then more of
/// Mateo's ("Reply 3", …); none: no reply yet.
pub fn open_thread_with(
    replies: u64,
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    Entity<ChannelScreen>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = focused_at(2, cx);
    cx.simulate_keystrokes("t");
    poke(&session, cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == id("thread")
            )
        })
        .expect("the thread asked for its replies");
    let reply = |name: &str, seq: u64, author: PersonId, words: &str, ago: i64| {
        let kind = MessageKind::Text(Body::plain(words));
        ChatMessage::new(
            id("thread"),
            id(name),
            seq,
            author,
            kind,
            NOW_MS - ago * MINUTE,
        )
    };
    let messages = (1..=replies)
        .map(|seq| match seq {
            1 => reply("r1", 1, id("mateo"), "I can.", 25),
            2 => reply("r2", 2, ada(), "Thanks!", 5),
            n => reply(&format!("r{n}"), n, id("mateo"), &format!("Reply {n}"), 4),
        })
        .collect();
    let history = History {
        messages,
        more_before: false,
        more_after: false,
        last_seq: replies,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(&session, cx);
    let shell = shell(&view, cx);
    let panel = shell
        .read_with(cx, |s, _| s.thread_panel().cloned())
        .expect("the thread shows");
    let replies = panel
        .read_with(cx, |p, _| p.replies().clone())
        .downcast::<ChannelScreen>()
        .expect("the replies are a channel screen");
    (view, server, session, replies, cx)
}

/// The open thread's composer.
pub fn thread_composer(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<ComposerView> {
    let shell = shell(view, cx);
    let panel = shell
        .read_with(cx, |s, _| s.thread_panel().cloned())
        .expect("the thread shows");
    let view = panel.read_with(cx, |p, _| p.composer().clone());
    cx.update(|_, cx| kizuna_desktop::shell::composer_of(&view, cx))
        .expect("the thread's composer")
}

/// Focus is in `composer`.
pub fn in_composer(composer: &Entity<ComposerView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| composer.read(cx).focus_handle(cx).is_focused(window))
}
