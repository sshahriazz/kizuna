//! What the channel's motion tests share (S6): #general open with real motion tokens and the
//! emoji art, a history of plain lines, and frames stepped on the test clock.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, ReactionCount};
use kizuna_desktop::app_view::AppView;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{
    ChatMessage, Command, Event, History, IdentityCommand, IdentityReply, MessageKind,
    MessagingCommand, MessagingReply, PersonId, Profile, Reply, Session,
};
use kizuna_ui_kit::emoji::{self, EmojiArt, TestArt};
use kizuna_ui_kit::theme;

use super::world::{id, shell, shell_window};
use super::{NOW_MS, TestServer, poke};

const MINUTE: i64 = 60_000;

pub fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

/// Message `name` (number `seq`) by `author`, saying `words`, today.
pub fn said(name: &str, seq: u64, author: PersonId, words: &str) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain(words));
    let at = NOW_MS - 90 * MINUTE + i64::try_from(seq).unwrap() * MINUTE;
    ChatMessage::new(id("general"), id(name), seq, author, kind, at)
}

/// `lines` lines of today (`m1`…), Aiko's and Mateo's in turn, the last with a reaction of
/// Aiko's.
pub fn history(lines: u64) -> History {
    let people = [id("aiko"), id("mateo")];
    let mut messages: Vec<ChatMessage> = (1..=lines)
        .map(|seq| {
            let author = people[usize::try_from(seq).unwrap() % 2];
            said(&format!("m{seq}"), seq, author, &format!("Line {seq}."))
        })
        .collect();
    if let Some(last) = messages.last_mut() {
        last.reactions = vec![ReactionCount {
            emoji: "👍".into(),
            count: 1,
            me: false,
        }];
    }
    History {
        messages,
        more_before: false,
        more_after: false,
        last_seq: lines,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

/// The server answers #general's first page (`history`) and who its people are.
fn answer(
    history: History,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .expect("the open channel asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(session, cx);
    if let Some(asked) =
        server.sent(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
    {
        let people = vec![
            Profile::new(ada(), "ada", "Ada"),
            Profile::new(id("aiko"), "aiko", "Aiko"),
            Profile::new(id("mateo"), "mateo", "Mateo"),
        ];
        server.say(Event::Reply(
            asked,
            Ok(Reply::Identity(IdentityReply::Profiles(people))),
        ));
        poke(session, cx);
    }
}

/// #general open on `lines` lines, in front, at 1400 × 900, with real motion and the emoji art,
/// once nothing moves.
pub fn open(
    lines: u64,
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1400.0), gpui::px(900.0)));
    answer(history(lines), &server, &session, cx);
    cx.update(|window, cx| {
        let art: Arc<dyn EmojiArt> = Arc::new(TestArt::new(8));
        emoji::set_art(Some(art), cx);
        theme::set_motion_zeroed(false, cx);
        window.activate_window();
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    quiet(cx);
    (view, server, session, cx)
}

/// One frame `ms` after the last; how many asked for it.
pub fn frame(cx: &mut VisualTestContext, ms: u64) -> usize {
    cx.executor().advance_clock(Duration::from_millis(ms));
    let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    ran
}

/// Frames 16 ms apart for `ms`, then until nothing asks for one; how many frames ran.
pub fn run(cx: &mut VisualTestContext, ms: u64) -> usize {
    let mut frames = 0;
    for _ in 0..ms / 16 {
        frame(cx, 16);
        frames += 1;
    }
    frames + quiet(cx)
}

/// Frames until nothing asks for one (at most three seconds); how many ran.
pub fn quiet(cx: &mut VisualTestContext) -> usize {
    for n in 0..190 {
        if frame(cx, 16) == 0 && frame(cx, 16) == 0 {
            return n;
        }
    }
    panic!("still asking for frames after three seconds");
}

pub fn ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap()
}

/// The open channel's screen.
pub fn screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<ChannelScreen> {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).channel_screen(cx))
        .expect("a channel is open")
}

/// Rows on screen now (positions in the whole list, 0 the oldest).
pub fn on_screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Vec<usize> {
    let screen = screen(view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    list.read_with(cx, |l, _| l.rows_on_screen())
}

/// The list moved to the row at `position` (as the arrow keys move it), once nothing moves.
pub fn select(view: &Entity<AppView>, position: usize, cx: &mut VisualTestContext) {
    let screen = screen(view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    list.update(cx, |l, cx| l.select(position, cx));
    cx.run_until_parked();
    quiet(cx);
}

/// How many rows the list holds (every message and its day).
pub fn total(view: &Entity<AppView>, cx: &mut VisualTestContext) -> usize {
    let screen = screen(view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    list.read_with(cx, |l, _| l.total())
}

/// The server takes your send (the last asked for) as message `sent`, number `seq`.
pub fn answer_send(
    seq: u64,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. })))
        .expect("your send went to the server");
    let sent = MessagingReply::MessageSent {
        id: id("sent"),
        seq,
        created_at_ms: NOW_MS,
        channel: id("general"),
        next_post_at_ms: None,
    };
    server.say(Event::Reply(asked, Ok(Reply::Messaging(sent))));
    poke(session, cx);
}
