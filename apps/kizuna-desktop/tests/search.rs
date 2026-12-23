//! Search, live (S15), headless: ⌘K opens the quick switcher, whose first results come from
//! the channels loaded and whose server results merge in; Enter opens the row there (a channel
//! not joined is joined first) and the switcher closes, its tree clean and matching its
//! snapshot. ⌘F opens the search overlay; it searches as the words are typed, once the typing
//! pauses (Enter: at once; the rest in `tests/search_filters.rs`), the field sways and "Searching…" is
//! said while it waits, the results show grouped under their channel with a clean tree
//! matching its snapshot, and opening one jumps to its message: the page around it loads in
//! the channel's list and the row is marked. Typing in either redraws only it.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, MessageHit, MessageMatches};
use kizuna_client_view::search::words;
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_feature_search::SearchHost;
use kizuna_feature_search::names::{SEARCH_VIEW, SWITCHER_VIEW};
use kizuna_session::{
    ApiError, BackendError, ChatMessage, Command, ConversationCommand, ConversationReply,
    ErrorCode, Event, History, HistoryAnchor, MessageKind, MessagingCommand, MessagingReply,
    Profile, RenderCounts, Reply, Session,
};
use support::admin::pause;
use support::world::{channel, id, shell, shell_window};
use support::{NOW_MS, TestServer, baseline, find, poke, snapshot};

const MINUTE: i64 = 60_000;

fn host(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<SearchHost> {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, _| s.search().clone())
}

fn place(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<Place> {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, cx| s.nav().read(cx).place())
}

/// Message `name` of #general at `seq`, by Mateo, saying `words`.
fn message(name: &str, seq: u64, words: &str) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain(words));
    let at = NOW_MS - 60 * MINUTE + i64::try_from(seq).unwrap() * MINUTE;
    ChatMessage::new(id("general"), id(name), seq, id("mateo"), kind, at)
}

/// A page of #general's history: `messages`, older ones before it.
fn page(messages: Vec<ChatMessage>, more_before: bool) -> History {
    let last_seq = messages.last().map_or(0, |m| m.seq);
    History {
        messages,
        more_before,
        more_after: false,
        last_seq,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

/// The server answers the last history request for #general with `history`.
fn answer_history(
    history: History,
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
        .expect("#general asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(session, cx);
}

/// Mateo is known, and #general shows its newest messages (none of them "old").
fn newest(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    server.say(Event::Pushed(kizuna_session::Push::ProfileUpdated(
        Profile::new(id("mateo"), "mateo", "Mateo"),
    )));
    let messages = (40..=50)
        .map(|seq| message(&format!("m{seq}"), seq, "Morning"))
        .collect();
    answer_history(page(messages, true), server, session, cx);
}

#[gpui::test]
fn the_switcher_finds_a_loaded_channel_and_enter_opens_it(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    let host = host(&view, cx);
    let switcher = host
        .read_with(cx, |h, _| h.switcher().cloned())
        .expect("⌘K opens the switcher");

    cx.simulate_input("des");
    cx.run_until_parked();
    let first = switcher.read_with(cx, |s, _| s.model().row(0).map(|r| r.label.clone()));
    assert_eq!(
        first.as_deref(),
        Some("design"),
        "from what is loaded, at once"
    );
    let channels = |c: &Command| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::SearchChannels { .. })
        )
    };
    assert!(server.sent(channels).is_none(), "the typing goes on");
    pause(cx);
    let asked = server.all_sent(channels);
    let [asked] = asked.as_slice() else {
        panic!("one request for the word, not one a letter: {asked:?}")
    };
    assert!(matches!(
        server.command(*asked),
        Some(Command::Conversation(ConversationCommand::SearchChannels { query, .. }))
            if query == "des"
    ));

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let dialog = find(&tree, "Dialog", |l| l == words::SWITCHER).expect("the switcher");
    assert!(
        find(&tree, "ListBox", |l| l == words::SWITCHER_RESULTS).is_some(),
        "{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("search-switcher", &dialog.outline());

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
    assert!(host.read_with(cx, |h, _| h.switcher().is_none()), "closed");
}

#[gpui::test]
fn a_channel_the_server_found_is_joined_then_opened(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    let host = host(&view, cx);
    let switcher = host.read_with(cx, |h, _| h.switcher().cloned()).unwrap();
    cx.simulate_input("web");
    pause(cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::SearchChannels { .. })
            )
        })
        .expect("the server is asked");
    let mut found = channel("acme", "web-design", 2);
    found.joined = false;
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::ChannelMatches(
            vec![found.clone()],
        ))),
    ));
    poke(&session, cx);
    let row = switcher.read_with(cx, |s, _| s.model().row(0).cloned());
    let row = row.expect("the server's channel shows");
    assert_eq!(row.label, "web-design");
    assert_eq!(row.detail, format!("acme · {}", words::NOT_JOINED));

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(host.read_with(cx, |h, _| h.switcher().is_none()), "closed");
    let join = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::JoinChannel { channel })
                    if *channel == id("web-design")
            )
        })
        .expect("joined first");
    found.joined = true;
    server.say(Event::Reply(
        join,
        Ok(Reply::Conversation(ConversationReply::Membership(found))),
    ));
    poke(&session, cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("web-design"))));
}

#[gpui::test]
fn a_search_result_opens_its_message_in_context(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    let host = host(&view, cx);
    let search = host
        .read_with(cx, |h, _| h.search().cloned())
        .expect("⌘F opens the search overlay");

    cx.simulate_input("rail");
    cx.run_until_parked();
    assert!(
        server
            .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SearchMessages(_))))
            .is_none(),
        "nothing while the typing goes on"
    );
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::SearchMessages(q)) if q.query == "rail"
            )
        })
        .expect("Enter searches at once");
    // Motion is zeroed: `delay-pending` is over at once.
    let said = search.read_with(cx, |s, _| s.said().to_string());
    assert_eq!(said, words::SEARCHING);

    let hit = MessageHit {
        message: message("old", 5, "Fixed the rail spacing today"),
        snippet: "Fixed the rail spacing today".into(),
        highlights: vec![(10, 14)],
        channel: id("general"),
    };
    let matches = MessageMatches {
        hits: vec![hit],
        next_cursor: None,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::Matches(matches))),
    ));
    poke(&session, cx);
    let said = search.read_with(cx, |s, _| s.said().to_string());
    assert_eq!(said, words::results(1, 1, false));

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    let dialog = find(&tree, "Dialog", |l| l == words::SEARCH).expect("the overlay");
    assert!(
        find(&tree, "ListBox", |l| l == words::RESULTS).is_some(),
        "{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("search-overlay", &dialog.outline());

    // Enter opens the result: the overlay closes, the page around it loads.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(host.read_with(cx, |h, _| h.search().is_none()), "closed");
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
    let around = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory {
                anchor: HistoryAnchor::AroundId(m),
                ..
            }) if *m == id("old")
        )
    });
    assert!(around.is_some(), "the page around it is asked for");
    let messages = (1..=9)
        .map(|seq| match seq {
            5 => message("old", 5, "Fixed the rail spacing today"),
            _ => message(&format!("a{seq}"), seq, "Earlier"),
        })
        .collect();
    answer_history(page(messages, false), &server, &session, cx);
    let screen = shell(&view, cx)
        .read_with(cx, |s, cx| s.channel_screen(cx))
        .expect("#general shows");
    assert!(!screen.read_with(cx, |s, _| s.is_jumping()));
    // It landed there (its row's jumped-to tint is S6's motion, zeroed here).
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), Some(id("old")));
}

#[gpui::test]
fn typing_in_the_switcher_or_the_overlay_redraws_only_it(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    newest(&server, &session, cx);
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.snapshot().contains_key(SWITCHER_VIEW));

    let before = counts.snapshot();
    cx.simulate_input("g");
    cx.run_until_parked();
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, [SWITCHER_VIEW]);

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    let before = counts.snapshot();
    cx.simulate_input("rail");
    cx.run_until_parked();
    let redrawn = support::regions(counts.since(&before));
    assert!(
        redrawn.iter().all(|v| *v == SEARCH_VIEW),
        "typing redraws the overlay at most: {redrawn:?}"
    );
}

#[gpui::test]
fn the_keyboards_place_stays_on_its_row_when_the_server_reranks(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    let switcher = host(&view, cx)
        .read_with(cx, |h, _| h.switcher().cloned())
        .unwrap();
    cx.simulate_input("des");
    pause(cx);
    let label = |s: &kizuna_feature_search::SwitcherView| {
        s.model().row(s.current()).map(|r| r.label.clone())
    };
    assert_eq!(
        switcher.read_with(cx, |s, _| label(s)).as_deref(),
        Some("design")
    );

    // The server finds #des, which ranks above #design: the place stays on #design.
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::SearchChannels { .. })
            )
        })
        .unwrap();
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::ChannelMatches(
            vec![channel("acme", "des", 3)],
        ))),
    ));
    poke(&session, cx);
    let first = switcher.read_with(cx, |s, _| s.model().row(0).map(|r| r.label.clone()));
    assert_eq!(first.as_deref(), Some("des"), "re-ranked");
    assert_eq!(
        switcher.read_with(cx, |s, _| label(s)).as_deref(),
        Some("design")
    );
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
}

#[gpui::test]
fn a_join_refused_after_the_switcher_closed_is_said(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    cx.simulate_input("web");
    pause(cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::SearchChannels { .. })
            )
        })
        .unwrap();
    let mut found = channel("acme", "web-design", 2);
    found.joined = false;
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::ChannelMatches(
            vec![found],
        ))),
    ));
    poke(&session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let host = host(&view, cx);
    assert!(host.read_with(cx, |h, _| h.switcher().is_none()), "closed");
    let join = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::JoinChannel { .. })
            )
        })
        .unwrap();
    let error = ApiError::new(ErrorCode::Forbidden, "That channel is private now.");
    server.say(Event::Reply(join, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert_eq!(
        host.read_with(cx, |h, _| h.said().to_string()),
        "That channel is private now."
    );
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
}
