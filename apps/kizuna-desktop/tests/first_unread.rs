//! Jumping to the first unread message (G48), headless: #general was read up to seq 40 and its
//! newest is 10,000, so it opens on the newest page with the "Jump to first unread" pill. The
//! pill, pressed from the keyboard, asks for the page around the first unread (seq 41) in one
//! go, never older pages one at a time; once it comes, the list lands on that message as its
//! keyboard place (focus on the list, the pill gone) and says it politely. A page that
//! couldn't be loaded is said; the reader moving the list (the keys, the wheel, Jump to
//! present) or leaving the channel calls the jump off, and the store drops its page.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, ReadState, ReadStateCommand, ReadStateReply};
use kizuna_desktop::app_view::AppView;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{
    ApiError, BackendError, ChannelHead, ChatMessage, Command, ErrorCode, Event, History,
    HistoryAnchor, MessageKind, MessagingCommand, MessagingReply, Push, Reply, Session,
};
use support::world::{answer_channels, connected, id, shell, workspace};
use support::{NOW_MS, TestServer, activate, kit, poke, signed_in, stage, window};

const MINUTE: i64 = 60_000;
/// #general's newest message.
const HEAD: u64 = 10_000;
/// Read up to here: the first unread is the next one.
const READ: u64 = 40;

/// Message seq `seq` of #general, "Line {seq}." by Mateo.
fn message(seq: u64) -> ChatMessage {
    let at = NOW_MS - i64::try_from(HEAD - seq).unwrap() * MINUTE;
    ChatMessage::new(
        id("general"),
        id(&format!("m-{seq}")),
        seq,
        id("mateo"),
        MessageKind::Text(Body::plain(format!("Line {seq}."))),
        at,
    )
}

/// The messages `seqs` of #general as one page.
fn page(seqs: std::ops::RangeInclusive<u64>) -> History {
    let (first, last) = (*seqs.start(), *seqs.end());
    History {
        messages: seqs.map(message).collect(),
        more_before: first > 1,
        more_after: last < HEAD,
        last_seq: HEAD,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

/// A signed-in window whose #general was read up to [`READ`], its newest [`HEAD`], open on its
/// newest page (the first unread far above it).
fn unread_window(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    let reads = server
        .sent(|c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::FetchReadStates { .. })
            )
        })
        .expect("the read states were asked for");
    let state = ReadState {
        channel: id("general"),
        workspace: Some(id("acme")),
        last_read_seq: READ,
        last_read_message: None,
        mention_count: 0,
        last_mention_seq: 0,
    };
    server.say(Event::Reply(
        reads,
        Ok(Reply::ReadState(ReadStateReply::ReadStates(vec![state]))),
    ));
    server.say(Event::Pushed(Push::ChannelHeadAdvanced(ChannelHead {
        workspace_id: Some(id("acme")),
        channel_id: id("general"),
        last_seq: HEAD,
        last_message_seq: HEAD,
        last_message_id: Some(id("m-head")),
        last_message_at_ms: NOW_MS,
        pin_count: 0,
    })));
    poke(&session, cx);
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("acme"))));
    poke(&session, cx);
    answer_channels(&server, &session, "acme", cx);
    let newest = history_asked(&server, |a| matches!(a, HistoryAnchor::Latest))
        .expect("the newest page was asked for");
    answer(newest, page(HEAD - 99..=HEAD), &server, &session, cx);
    (view, server, session, cx)
}

/// The last history request for #general whose anchor `which` matches.
fn history_asked(
    server: &TestServer,
    which: impl Fn(&HistoryAnchor) -> bool,
) -> Option<kizuna_session::CommandId> {
    server.sent(|c| {
        matches!(c, Command::Messaging(MessagingCommand::FetchHistory { channel, anchor, .. })
            if *channel == id("general") && which(anchor))
    })
}

fn answer(
    asked: kizuna_session::CommandId,
    page: History,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(page))),
    ));
    poke(session, cx);
}

/// The open channel's screen.
fn screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<ChannelScreen> {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).channel_screen(cx))
        .expect("a channel is open")
}

/// The older pages asked for so far.
fn older_asks(server: &TestServer) -> usize {
    server
        .all_sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory {
                    anchor: HistoryAnchor::Before(_),
                    ..
                })
            )
        })
        .len()
}

/// The top pill, focused, pressed with Enter.
fn press_the_pill(screen: &Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    let pill = screen.read_with(cx, |s, cx| s.first_unread_pill().read(cx).focus_handle(cx));
    cx.update(|window, cx| window.focus(&pill, cx));
    activate(cx, "enter");
}

#[gpui::test]
fn the_pill_loads_the_page_around_the_first_unread_and_lands_on_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = unread_window(cx);
    let screen = screen(&view, cx);
    let shows_pill = |cx: &mut VisualTestContext| {
        screen.read_with(cx, |s, cx| s.first_unread_pill().read(cx).offer().is_some())
    };
    assert!(shows_pill(cx), "the first unread is above what is loaded");
    let older = older_asks(&server);

    press_the_pill(&screen, cx);
    let around = history_asked(&server, |a| *a == HistoryAnchor::AroundSeq(READ + 1))
        .expect("the page around the first unread is asked for");
    assert_eq!(older_asks(&server), older, "no older pages one at a time");
    assert!(screen.read_with(cx, |s, _| s.is_seeking()));

    answer(around, page(1..=120), &server, &session, cx);
    assert!(!screen.read_with(cx, |s, _| s.is_seeking()), "arrived");
    assert_eq!(
        screen.read_with(cx, |s, _| s.landed()),
        Some(id("m-41")),
        "on the first unread message"
    );
    let said = screen.read_with(cx, |s, _| s.announced());
    assert!(
        said.starts_with("New messages: ") && said.contains("Line 41."),
        "said politely: {said}"
    );
    let list = screen.read_with(cx, |s, _| s.list().clone());
    let on_list = cx.update(|window, cx| list.read(cx).focus_handle(cx).is_focused(window));
    assert!(on_list, "focus went from the pill to the list");
    let place = list.read_with(cx, |l, _| l.active());
    let first = list.read_with(cx, |l, _| l.first_loaded());
    let row = screen.read_with(cx, |s, _| {
        s.model()
            .position(kizuna_client_view::channel::RowKey::Message(id("m-41")))
    });
    assert_eq!(
        place,
        row.map(|d| d + first),
        "its row is the keyboard's place"
    );
    assert!(
        !shows_pill(cx),
        "the first unread is on screen: the pill goes"
    );
}

#[gpui::test]
fn a_first_unread_page_that_fails_is_said(cx: &mut TestAppContext) {
    let (view, server, session, cx) = unread_window(cx);
    let screen = screen(&view, cx);
    press_the_pill(&screen, cx);
    let around = history_asked(&server, |a| matches!(a, HistoryAnchor::AroundSeq(_))).unwrap();
    let failure = ApiError::new(ErrorCode::NotFound, "Not there.");
    server.say(Event::Reply(around, Err(BackendError::Api(failure))));
    poke(&session, cx);
    assert!(!screen.read_with(cx, |s, _| s.is_seeking()));
    assert_eq!(
        screen.read_with(cx, |s, _| s.announced()),
        "Couldn't load the first unread message."
    );
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), None);
}

#[gpui::test]
fn the_way_to_the_first_unread_stops_when_the_reader_moves(cx: &mut TestAppContext) {
    let (view, server, _session, cx) = unread_window(cx);
    let screen = screen(&view, cx);
    let list = screen.read_with(cx, |s, _| s.list().clone());
    let seeking = |cx: &mut VisualTestContext| screen.read_with(cx, |s, _| s.is_seeking());
    let stops = |server: &TestServer| {
        server
            .all_sent(|c| {
                matches!(
                    c,
                    Command::Messaging(MessagingCommand::FetchHistory {
                        anchor: HistoryAnchor::AroundSeq(_),
                        ..
                    })
                )
            })
            .len()
    };
    let seek = |cx: &mut VisualTestContext| {
        screen.update(cx, |s, cx| s.first_unread(cx));
        cx.run_until_parked();
        assert!(seeking(cx), "on the way while its page loads");
    };
    let asked_before = stops(&server);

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
    assert!(
        stops(&server) > asked_before,
        "each time its page was asked for"
    );
}

#[gpui::test]
fn the_pill_calls_off_a_jump_on_its_way_when_the_first_unread_is_loaded(cx: &mut TestAppContext) {
    let (view, server, session, cx) = unread_window(cx);
    let screen = screen(&view, cx);
    press_the_pill(&screen, cx);
    let around = history_asked(&server, |a| *a == HistoryAnchor::AroundSeq(READ + 1)).unwrap();
    answer(around, page(1..=120), &server, &session, cx);
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), Some(id("m-41")));

    // A jump to a message far below is on its way when the pill is pressed again.
    screen.update(cx, |s, cx| s.jump_to(id("m-5000"), cx));
    cx.run_until_parked();
    assert!(screen.read_with(cx, |s, _| s.is_jumping()));
    let jump = history_asked(&server, |a| matches!(a, HistoryAnchor::AroundId(_)))
        .expect("the page around the message was asked for");
    // The pill's press (the pill itself shows once the list has moved away; the jump hasn't
    // moved it yet).
    screen.update(cx, |s, cx| s.first_unread(cx));
    cx.run_until_parked();
    assert!(!screen.read_with(cx, |s, _| s.is_jumping()), "called off");

    // Its page comes late: the list stays at the first unread.
    answer(jump, page(4_950..=5_050), &server, &session, cx);
    let row = screen.read_with(cx, |s, _| {
        s.model()
            .position(kizuna_client_view::channel::RowKey::Message(id("m-41")))
    });
    assert!(row.is_some(), "the first unread's page stays loaded");
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), Some(id("m-41")));
}
