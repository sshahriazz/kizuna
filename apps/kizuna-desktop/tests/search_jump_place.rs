//! Where a search result's message shows (G109; docs/04 §7.3 row 22), headless: in the middle
//! of its list, with what is around it; a reply inside its thread in the right panel, marked
//! there, while the channel's list shows the thread's root; a forum post's reply in the post.

#![allow(clippy::unwrap_used)]

mod forum_world;
mod support;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::{
    Body, ChannelId, MessageHit, MessageId, MessageMatches, Thread, ThreadSummary,
};
use kizuna_desktop::shell::Shell;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{
    ChatMessage, Command, CommandId, ConversationCommand, ConversationReply, Event, History,
    HistoryAnchor, MessageKind, MessagingCommand, MessagingReply, Reply, Session,
};
use support::world::{id, shell, shell_window};
use support::{NOW_MS, TestServer, poke};

const MINUTE: i64 = 60_000;

fn message(channel: &str, name: &str, seq: u64) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain("Fixed the rail spacing"));
    let at = NOW_MS - 90 * MINUTE + i64::try_from(seq).unwrap() * MINUTE;
    ChatMessage::new(id(channel), id(name), seq, id("mateo"), kind, at)
}

/// `channel`'s messages 1 to 60, named `<prefix>1` on.
fn page(channel: &str, prefix: &str, threads: Vec<ThreadSummary>) -> History {
    History {
        messages: (1..=60)
            .map(|seq| message(channel, &format!("{prefix}{seq}"), seq))
            .collect(),
        more_before: false,
        more_after: false,
        last_seq: 60,
        quoted: Vec::new(),
        threads,
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

/// The last request for `channel`'s history, and where it asked.
fn history(server: &TestServer, channel: &str) -> (CommandId, HistoryAnchor) {
    let want: ChannelId = id(channel);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == want
            )
        })
        .unwrap_or_else(|| panic!("{channel}'s history was asked for"));
    match server.command(asked) {
        Some(Command::Messaging(MessagingCommand::FetchHistory { anchor, .. })) => (asked, anchor),
        other => panic!("{other:?}"),
    }
}

fn answer(
    server: &TestServer,
    session: &Entity<Session>,
    (asked, history): (CommandId, History),
    cx: &mut VisualTestContext,
) {
    let reply = MessagingReply::History(history);
    server.say(Event::Reply(asked, Ok(Reply::Messaging(reply))));
    poke(session, cx);
}

/// ⌘F, "rail", Enter; the server finds `found` in `channel`; Enter opens it.
fn open_result(
    channel: &str,
    found: ChatMessage,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    cx.simulate_input("rail");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SearchMessages(_))))
        .expect("Enter searches");
    let hit = MessageHit {
        message: found,
        snippet: "Fixed the rail spacing".into(),
        highlights: vec![(10, 14)],
        channel: id(channel),
    };
    let matches = MessagingReply::Matches(MessageMatches {
        hits: vec![hit],
        next_cursor: None,
    });
    server.say(Event::Reply(asked, Ok(Reply::Messaging(matches))));
    poke(session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// The replies' screen in the right panel.
fn replies(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Entity<ChannelScreen> {
    shell.read_with(cx, |s, cx| {
        let panel = s.thread_panel().expect("the thread is open");
        let replies = panel.read(cx).replies().clone();
        replies.downcast::<ChannelScreen>().unwrap()
    })
}

/// `screen` landed on `message`, as near the middle of the window as a list under a header
/// and over a composer is.
fn centred(screen: &Entity<ChannelScreen>, message: MessageId, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let list = screen.read_with(cx, |s, _| {
        assert_eq!(s.landed(), Some(message));
        assert!(!s.is_jumping());
        s.list().clone()
    });
    let row = cx
        .read_entity(&list, |l, _| l.active_bounds())
        .expect("its row is drawn and is the keyboard's place");
    let middle = f32::from(row.center().y);
    assert!((350.0..=650.0).contains(&middle), "in the middle: {middle}");
}

#[gpui::test]
fn a_result_shows_in_the_middle_of_its_channel(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    let (asked, _) = history(&server, "general");
    answer(&server, &session, (asked, page("general", "m", vec![])), cx);
    open_result(
        "general",
        message("general", "m30", 30),
        &server,
        &session,
        cx,
    );
    let screen = shell(&view, cx)
        .read_with(cx, |s, cx| s.channel_screen(cx))
        .unwrap();
    centred(&screen, id("m30"), cx);
}

#[gpui::test]
fn a_reply_shows_inside_its_thread_and_the_root_in_the_channel(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    let summary = ThreadSummary {
        thread: id("thread"),
        channel: id("general"),
        root: id("m30"),
        reply_count: 60,
        last_reply_at_ms: NOW_MS,
        recent_authors: Vec::new(),
        last_message_seq: 60,
    };
    let (asked, _) = history(&server, "general");
    let general = page("general", "m", vec![summary]);
    answer(&server, &session, (asked, general), cx);
    open_result(
        "general",
        message("thread", "r30", 30),
        &server,
        &session,
        cx,
    );

    let shell = shell(&view, cx);
    let main = shell.read_with(cx, |s, cx| s.channel_screen(cx)).unwrap();
    centred(&main, id("m30"), cx);
    let open = shell.read_with(cx, |s, cx| s.thread_panel().unwrap().read(cx).thread());
    assert_eq!(open.root, Some(id("m30")), "known from its summary");
    let replies = replies(&shell, cx);
    assert!(replies.read_with(cx, |s, _| s.is_jumping()));
    let (asked, anchor) = history(&server, "thread");
    assert_eq!(anchor, HistoryAnchor::AroundId(id("r30")));
    answer(&server, &session, (asked, page("thread", "r", vec![])), cx);
    centred(&replies, id("r30"), cx);
}

#[gpui::test]
fn a_reply_in_a_thread_unknown_here_shows_its_root_once_looked_up(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    let (asked, _) = history(&server, "general");
    // No summary of the thread: the channel's page came before it began, say.
    answer(&server, &session, (asked, page("general", "m", vec![])), cx);
    let found = message("thread", "r30", 30);
    open_result("general", found, &server, &session, cx);

    let shell = shell(&view, cx);
    let main = shell.read_with(cx, |s, cx| s.channel_screen(cx)).unwrap();
    assert_eq!(main.read_with(cx, |s, _| s.landed()), None, "no root yet");
    let replies = replies(&shell, cx);
    assert!(
        replies.read_with(cx, |s, _| s.is_jumping()),
        "the reply waits for nothing"
    );
    let lookups = server.all_sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::FetchThreads { .. })
        )
    });
    let [lookup] = lookups[..] else {
        panic!("looked up once: {lookups:?}")
    };
    let thread = Thread {
        id: id("thread"),
        channel: id("general"),
        root: Some(id("m30")),
        workspace: Some(id("acme")),
        created_by: Some(id("mateo")),
        created_at_ms: 1,
        following: false,
    };
    let reply = ConversationReply::Threads(vec![thread]);
    server.say(Event::Reply(lookup, Ok(Reply::Conversation(reply))));
    poke(&session, cx);
    centred(&main, id("m30"), cx);
}

#[gpui::test]
fn a_forum_posts_reply_shows_inside_the_post(cx: &mut TestAppContext) {
    let (shell, server, session, cx) = forum_world::ideas_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    open_result("ideas", message("search", "p30", 30), &server, &session, cx);
    let replies = replies(&shell, cx);
    let (asked, anchor) = history(&server, "search");
    assert_eq!(anchor, HistoryAnchor::AroundId(id("p30")));
    answer(&server, &session, (asked, page("search", "p", vec![])), cx);
    centred(&replies, id("p30"), cx);
}
