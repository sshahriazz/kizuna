//! The message list, live (S4), headless: an open channel shows the skeleton until its first
//! page comes, then every kind of row (day dividers, a run of messages with its continuation,
//! a reply that mentions you with inline code, a code block, your own message edited with a
//! link card, a jumbo emoji, reactions and a thread under a message, someone joining, a deleted
//! message) with a clean tree matching its snapshot; a connection update redraws neither the
//! screen nor its list, and a new message redraws the list, shows and is said politely (several
//! at once, after a wait, as their count). Scrolling through a history longer than the model's
//! window never draws a blank row (by the keys, or by the wheel with older pages loading), and the
//! channel is read only while its window is in front.

#![allow(clippy::unwrap_used)]

mod support;

use std::collections::HashSet;

use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::body::{Builder, Line, Marks, Mention};
use kizuna_client_core::backend::{Body, LinkCard, ReactionCount, ThreadSummary};
use kizuna_desktop::app_view::AppView;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_feature_messaging::names::BLANK_ROW;
use kizuna_feature_messaging::names::{LIST_VIEW, SCREEN_VIEW};
use kizuna_session::{
    ChatMessage, Command, CommandId, Event, History, HistoryAnchor, IdentityCommand, IdentityReply,
    MessageKind, MessagingCommand, MessagingReply, PersonId, Profile, Push, RenderCounts, Reply,
    Session,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::a11y::Snapshot;
use support::world::{connected, id, shell, shell_window};
use support::{NOW_MS, TestServer, baseline, find, poke, snapshot, wait};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Whether any node's name `matches`.
fn labelled(tree: &Snapshot, matches: impl Fn(&str) -> bool) -> bool {
    tree.root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref().is_some_and(&matches))
}

/// Ada, the signed-in person (`support::signed_in`).
fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

/// Message `name` at `seq` of #general by `author`, saying `kind` at `at_ms`.
fn message(name: &str, seq: u64, author: PersonId, kind: MessageKind, at_ms: i64) -> ChatMessage {
    ChatMessage::new(id("general"), id(name), seq, author, kind, at_ms)
}

fn text(words: &str) -> MessageKind {
    MessageKind::Text(Body::plain(words))
}

/// Mateo's reply: "@Ada the `Marks` type moved."
fn mention_with_code() -> MessageKind {
    let plain = Marks::default();
    let code = Marks {
        code: true,
        ..Marks::default()
    };
    let mut body = Builder::new();
    body.line(Line::Paragraph);
    body.mention(Mention::Person(ada()));
    body.text(" the ", &plain);
    body.text("Marks", &code);
    body.text(" type moved.", &plain);
    MessageKind::Text(body.body(format!("<@{}> the `Marks` type moved.", ada())))
}

/// Lars's code block.
fn code() -> MessageKind {
    let mut body = Builder::new();
    body.line(Line::Code {
        lang: "rust".into(),
    });
    body.text("fn main() {}", &Marks::default());
    MessageKind::Text(body.body("```rust\nfn main() {}\n```"))
}

/// #general's history: yesterday's run of two, then today's rows of every other kind.
fn history() -> History {
    let (aiko, mateo, lars, priya) = (id("aiko"), id("mateo"), id("lars"), id("priya"));
    let yesterday = NOW_MS - DAY + 5 * HOUR + 42 * MINUTE; // 17:42 yesterday
    let today = NOW_MS - 3 * HOUR + 15 * MINUTE; // 09:15

    let mut first = message("m1", 1, aiko, text("The new tokens are in."), yesterday);
    first.reactions = vec![
        ReactionCount {
            emoji: "👍".into(),
            count: 3,
            me: true,
        },
        ReactionCount {
            emoji: "🎉".into(),
            count: 2,
            me: false,
        },
    ];
    first.thread = Some(id("thread"));
    let continued = message(
        "m2",
        2,
        aiko,
        text("Take a look when you can."),
        yesterday + MINUTE,
    );
    let mut reply = message("m3", 3, mateo, mention_with_code(), today);
    reply.reply_to = Some(id("m1"));
    reply.mentions.people = vec![ada()];
    let block = message("m4", 4, lars, code(), today + MINUTE);
    let mut edited = message(
        "m5",
        5,
        ada(),
        text("Notes are on https://example.com/notes"),
        today + 5 * MINUTE,
    );
    edited.edited_at_ms = Some(today + 6 * MINUTE);
    edited.link_cards = vec![LinkCard {
        url: "https://example.com/notes".into(),
        site: "example.com".into(),
        title: "Design notes".into(),
        description: "What changed in the tokens.".into(),
    }];
    let jumbo = message("m6", 6, ada(), text("👀"), today + 6 * MINUTE);
    let joined = message("m7", 7, priya, MessageKind::Joined, today + 10 * MINUTE);
    let deleted = message("m8", 8, mateo, MessageKind::Deleted, today + 11 * MINUTE);
    History {
        messages: vec![
            first, continued, reply, block, edited, jumbo, joined, deleted,
        ],
        more_before: false,
        more_after: false,
        last_seq: 8,
        quoted: Vec::new(),
        threads: vec![ThreadSummary {
            thread: id("thread"),
            channel: id("general"),
            root: id("m1"),
            reply_count: 4,
            last_reply_at_ms: yesterday + 30 * MINUTE,
            recent_authors: vec![mateo, lars],
            last_message_seq: 4,
        }],
    }
}

fn profiles() -> Vec<Profile> {
    vec![
        Profile::new(ada(), "ada", "Ada"),
        Profile::new(id("aiko"), "aiko", "Aiko"),
        Profile::new(id("mateo"), "mateo", "Mateo"),
        Profile::new(id("lars"), "lars", "Lars"),
        Profile::new(id("priya"), "priya", "Priya"),
    ]
}

/// The server answers #general's first page and, if asked, who its people are.
fn answer_history(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    answer_with(history(), server, session, cx);
}

/// The server answers #general's first page with `page` and, if asked, who its people are.
fn answer_with(
    page: History,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == id("general")
            )
        })
        .expect("the open channel asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(page))),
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

#[gpui::test]
fn the_open_channel_loads_then_shows_every_kind_of_row(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l == "Loading messages"),
        "the skeleton shows while the first page loads:\n{}",
        tree.root.outline()
    );

    answer_history(&server, &session, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("ListItem", "Yesterday"),
        ("ListItem", "Today"),
        ("Button", "Copy"),
        ("Toolbar", "Reactions"),
    ] {
        assert!(
            find(&tree, role, |l| l.starts_with(name)).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("channel", &outline);
}

#[gpui::test]
fn a_connection_update_redraws_neither_the_screen_nor_its_list(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    answer_history(&server, &session, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(SCREEN_VIEW), "{drawn:?}");
    assert!(drawn.contains_key(LIST_VIEW), "{drawn:?}");

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, ["status-bar"]);
}

#[gpui::test]
fn a_new_message_redraws_the_list_and_shows(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    answer_history(&server, &session, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    let before = counts.snapshot();
    let new = message("m9", 9, id("lars"), text("Shipping it."), NOW_MS - MINUTE);
    server.say(Event::Pushed(Push::MessagePosted(Box::new(new), None)));
    poke(&session, cx);
    let redrawn = counts.since(&before);
    assert!(redrawn.contains_key(LIST_VIEW), "{redrawn:?}");
    assert!(!redrawn.contains_key("status-bar"), "{redrawn:?}");
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("Shipping it.")),
        "the new message shows:\n{}",
        tree.root.outline()
    );
    let screen = screen(&view, cx);
    let said = screen.read_with(cx, |s, _| s.announced());
    assert!(
        said.contains("Shipping it."),
        "said as its row is: {said:?}"
    );

    // Two more at once: said (once the wait after the last is over; motion is zeroed here) as
    // their count.
    for (name, seq) in [("m10", 10), ("m11", 11)] {
        let new = message(name, seq, id("mateo"), text("And again."), NOW_MS - MINUTE);
        server.say(Event::Pushed(Push::MessagePosted(Box::new(new), None)));
    }
    poke(&session, cx);
    let quiet = cx.update(|_, cx| cx.theme().motion.delay.toast);
    wait(quiet, cx);
    assert_eq!(screen.read_with(cx, |s, _| s.announced()), "2 new messages");
}

/// The open channel's screen.
fn screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<ChannelScreen> {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).channel_screen(cx))
        .expect("a channel is open")
}

/// 360 messages of today, in runs of five by one author.
fn long_history() -> History {
    let people = [id("aiko"), id("mateo"), id("lars"), id("priya")];
    let start = NOW_MS - 7 * HOUR;
    let messages = (0..360u64)
        .map(|i| {
            let author = people[(i / 5) as usize % people.len()];
            let at = start + i as i64 * MINUTE;
            message(
                &format!("long-{i}"),
                i + 1,
                author,
                text(&format!("Line {i}.")),
                at,
            )
        })
        .collect();
    History {
        messages,
        more_before: false,
        more_after: false,
        last_seq: 360,
        quoted: Vec::new(),
        threads: Vec::new(),
    }
}

#[gpui::test]
fn scrolling_through_a_long_history_never_draws_a_blank_row(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    answer_with(long_history(), &server, &session, cx);
    let screen = screen(&view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    let total = list.read_with(cx, |l, _| l.total());
    assert!(total > 360, "every message and its day: {total}");
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let before = counts.snapshot();
    // From the newest to the oldest, a row at a time, as the arrow keys go.
    for position in (0..total).rev() {
        list.update(cx, |l, cx| l.select(position, cx));
        cx.run_until_parked();
    }
    let drawn = counts.since(&before);
    assert!(drawn.contains_key(LIST_VIEW), "{drawn:?}");
    assert!(
        !drawn.contains_key(BLANK_ROW),
        "a row drew blank: {drawn:?}"
    );
    let top = list.read_with(cx, |l, _| l.rows_on_screen());
    assert_eq!(top.first(), Some(&0), "the oldest row shows");
    let tree = snapshot(cx);
    assert!(
        labelled(&tree, |l| l.contains("Line 0.")),
        "the first message shows:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn the_channel_is_read_only_while_its_window_is_in_front(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.deactivate_window();
    answer_history(&server, &session, cx);
    let read = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.engine().read_states().read_seq(id("general")))
    };
    assert_ne!(read(cx), Some(8), "behind another window: not read");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert_eq!(read(cx), Some(8), "in front again: read up to the newest");
}

/// 100 messages of #general just below `below` (seq), in runs of five by one author.
fn page_below(below: u64) -> History {
    let people = [id("aiko"), id("mateo"), id("lars"), id("priya")];
    let first = below.saturating_sub(100).max(1);
    let messages = (first..below)
        .map(|seq| {
            let author = people[(seq / 5) as usize % people.len()];
            let at = NOW_MS - (20_000 - seq as i64) * MINUTE;
            let words = text(&format!("Line {seq}."));
            message(&format!("p-{seq}"), seq, author, words, at)
        })
        .collect();
    History {
        messages,
        more_before: first > 1,
        more_after: false,
        last_seq: 10_000,
        quoted: Vec::new(),
        threads: Vec::new(),
    }
}

/// Answers every older page #general asked for and hasn't had, with [`page_below`]. How many
/// it answered.
fn answer_older(
    answered: &mut HashSet<CommandId>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let older = |c: &Command| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory {
                anchor: HistoryAnchor::Before(_),
                ..
            })
        )
    };
    for asked in server.all_sent(older) {
        let Some(Command::Messaging(MessagingCommand::FetchHistory {
            anchor: HistoryAnchor::Before(seq),
            ..
        })) = server.command(asked)
        else {
            continue;
        };
        if answered.insert(asked) {
            let page = Reply::Messaging(MessagingReply::History(page_below(seq)));
            server.say(Event::Reply(asked, Ok(page)));
            poke(session, cx);
        }
    }
}

#[gpui::test]
fn the_wheel_through_older_pages_never_draws_a_blank_row(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    answer_with(page_below(10_001), &server, &session, cx);
    let screen = screen(&view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let before = counts.snapshot();
    let middle = cx.update(|window, _| window.viewport_size()) / 2.0;
    let mut answered = HashSet::new();
    // Up, 120 px a step as a wheel goes, older pages loading as it nears them (G52's history).
    for _ in 0..600 {
        cx.simulate_event(gpui::ScrollEvent {
            position: gpui::point(middle.width, middle.height),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(120.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        answer_older(&mut answered, &server, &session, cx);
    }
    let drawn = counts.since(&before);
    assert!(answered.len() > 5, "older pages loaded: {}", answered.len());
    assert!(drawn.contains_key(LIST_VIEW), "{drawn:?}");
    assert!(
        !drawn.contains_key(BLANK_ROW),
        "a row drew blank: {drawn:?}"
    );
    let top = list.read_with(cx, |l, _| l.rows_on_screen().first().copied());
    assert!(top.is_some(), "rows show");
}

#[gpui::test]
fn the_way_to_the_first_unread_stops_when_the_reader_moves(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    // Older pages to load, and the first unread somewhere among them.
    let mut page = long_history();
    page.more_before = true;
    answer_with(page, &server, &session, cx);
    let screen = screen(&view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    let seeking = |cx: &mut VisualTestContext| screen.read_with(cx, |s, _| s.is_seeking());
    let seek = |cx: &mut VisualTestContext| {
        screen.update(cx, |s, cx| s.first_unread(cx));
        cx.run_until_parked();
        assert!(seeking(cx), "on the way while older pages load");
    };

    // The keyboard.
    seek(cx);
    let focus = list.read_with(cx, |l, cx| l.focus_handle(cx));
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.dispatch_action(kizuna_ui_kit::SelectPrev);
    cx.run_until_parked();
    assert!(!seeking(cx), "the keys stop it");

    // The wheel.
    seek(cx);
    let middle = cx.update(|window, _| window.viewport_size()) / 2.0;
    cx.simulate_event(gpui::ScrollEvent {
        position: gpui::point(middle.width, middle.height),
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-120.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(!seeking(cx), "the wheel stops it");

    // Jump to present.
    seek(cx);
    list.update(cx, |l, cx| l.jump_to_latest(cx));
    cx.run_until_parked();
    assert!(!seeking(cx), "Jump to present stops it");

    // Another channel.
    seek(cx);
    screen.update(cx, |s, cx| s.leave(cx));
    assert!(!seeking(cx), "leaving the channel stops it");
}
