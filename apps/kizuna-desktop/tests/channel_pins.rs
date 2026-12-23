//! The pins panel's cards (G45), headless: Enter or a press shows the message in the
//! conversation, which takes focus; one far back loads the page around it, one deleted
//! meanwhile is said; Delete unpins, and focus goes on to the card in its place, then Close.

#![allow(clippy::unwrap_used)]

mod dms_world;
mod support;

use std::time::Duration;

use dms_world::{dm_window, focused};
use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, Pin, PinChange, Push};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_feature_channels::TogglePins;
use kizuna_session::{
    ApiError, BackendError, ChannelId, ChatMessage, Command, ErrorCode, Event, History,
    HistoryAnchor, MessageKind, MessagingCommand, MessagingReply, Reply, Session,
};
use support::steps::{answer, me, outline, tab_to};
use support::world::{id, region, shell, shell_window};
use support::{NOW_MS, TestServer, find, poke, snapshot, wait};

fn message(name: &str, seq: u64) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain(format!("Pinned {name}")));
    ChatMessage::new(id("general"), id(name), seq, me(), kind, NOW_MS - 60_000)
}

/// #general on its newest messages ("here" among them), with "here" and "far" pinned.
fn pinned(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1000.0)));
    let history = History {
        messages: vec![message("here", 90), message("latest", 91)],
        more_before: true,
        last_seq: 91,
        ..History::default()
    };
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })),
        Reply::Messaging(MessagingReply::History(history)),
        cx,
    );
    cx.dispatch_action(TogglePins);
    wait(Duration::from_secs(2), cx);
    let pin = |name: &str, seq| Pin {
        message: message(name, seq),
        pinned_by: Some(me()),
        pinned_at_ms: NOW_MS - 60_000,
    };
    let pins = vec![pin("here", 90), pin("far", 3)];
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Messaging(MessagingCommand::FetchPins { .. })),
        Reply::Messaging(MessagingReply::Pins(pins)),
        cx,
    );
    (view, server, session, cx)
}

fn card(words: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "Button", |l| l.contains(words)).is_some_and(|n| n.focused)
}

#[gpui::test]
fn enter_shows_the_pinned_message_in_its_place(cx: &mut TestAppContext) {
    let (view, server, session, cx) = pinned(cx);
    let shell = shell(&view, cx);
    tab_to("Button", |l| l.contains("Pinned here"), cx);
    support::activate(cx, "enter");
    let screen = shell.read_with(cx, |s, cx| s.channel_screen(cx)).unwrap();
    assert_eq!(screen.read_with(cx, |s, _| s.landed()), Some(id("here")));
    assert_eq!(region(&shell, cx), Some("main"));

    // The other is far back: the page around it, asked for once.
    tab_to("Button", |l| l.contains("Pinned here"), cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(card("Pinned far", cx), "{}", outline(cx));
    support::activate(cx, "enter");
    let around = |c: &Command| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory { anchor: HistoryAnchor::AroundId(m), .. })
                if *m == id("far")
        )
    };
    assert_eq!(server.all_sent(around).len(), 1);
    assert!(screen.read_with(cx, |s, _| s.is_jumping()));
    // It was deleted meanwhile: said, and the conversation stays where it was.
    let gone = ApiError::new(ErrorCode::NotFound, "That message is gone.");
    let asked = server.sent(around).unwrap();
    server.say(Event::Reply(asked, Err(BackendError::Api(gone))));
    poke(&session, cx);
    assert!(!screen.read_with(cx, |s, _| s.is_jumping()));
    // In a toast everyone sees, with the server's reason, once.
    let said = snapshot(cx)
        .root
        .walk()
        .into_iter()
        .filter_map(|(_, n)| n.label.clone())
        .filter(|l| l == "Couldn't open that message. That message is gone.")
        .count();
    assert_eq!(said, 1, "{}", outline(cx));
    let place = shell.read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::Channel(id("general"))));
}

#[gpui::test]
fn the_keyboards_card_is_kept_in_sight(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = pinned(cx);
    let pins = (0..40)
        .map(|n| Pin {
            message: message(&format!("p{n}"), n),
            pinned_by: Some(me()),
            pinned_at_ms: NOW_MS - 60_000,
        })
        .collect();
    // Opened again: 40 of them.
    cx.dispatch_action(TogglePins);
    wait(Duration::from_secs(2), cx);
    cx.dispatch_action(TogglePins);
    wait(Duration::from_secs(2), cx);
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Messaging(MessagingCommand::FetchPins { .. })),
        Reply::Messaging(MessagingReply::Pins(pins)),
        cx,
    );
    tab_to("Button", |l| l.contains("Pinned p0"), cx);
    let seen = |name: &'static str, cx: &mut VisualTestContext| {
        cx.debug_bounds(name)
            .is_some_and(|b| b.top() >= gpui::px(0.0) && b.bottom() <= gpui::px(1000.0))
    };
    assert!(seen("pin-0", cx) && !seen("pin-39", cx));
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    assert!(
        card("Pinned p39", cx) && seen("pin-39", cx),
        "{}",
        outline(cx)
    );
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    assert!(card("Pinned p0", cx) && seen("pin-0", cx));
}

#[gpui::test]
fn delete_unpins_and_focus_goes_on(cx: &mut TestAppContext) {
    let (view, server, session, cx) = dm_window(cx);
    let aiko: ChannelId = id("with-aiko");
    shell(&view, cx).update(cx, |s, cx| {
        s.nav().update(cx, |nav, cx| nav.open(Place::Dm(aiko), cx));
    });
    cx.dispatch_action(TogglePins);
    wait(Duration::from_secs(2), cx);
    let pins = ["here", "far"].map(|name| Pin {
        message: ChatMessage {
            channel_id: aiko,
            ..message(name, 2)
        },
        pinned_by: Some(me()),
        pinned_at_ms: NOW_MS - 60_000,
    });
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Messaging(MessagingCommand::FetchPins { .. })),
        Reply::Messaging(MessagingReply::Pins(pins.to_vec())),
        cx,
    );
    let unpins = |server: &TestServer, name: &str| {
        let which = |c: &Command| {
            matches!(c, Command::Messaging(MessagingCommand::UnpinMessage { message, .. })
                if *message == id(name))
        };
        server.all_sent(which).len()
    };
    let gone = |name: &str| {
        Event::Pushed(Push::MessageUnpinned(PinChange {
            channel: aiko,
            message: id(name),
            person: me(),
            pin_count: 0,
            seq: 0,
        }))
    };
    tab_to("Button", |l| l.contains("Pinned here"), cx);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(unpins(&server, "here"), 1, "{}", outline(cx));
    server.say(gone("here"));
    poke(&session, cx);
    assert!(card("Pinned far", cx), "{}", outline(cx));
    // Its Unpin is the next Tab stop; the last one gone, focus is on Close.
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    support::activate(cx, "enter");
    assert_eq!(unpins(&server, "far"), 1, "{}", outline(cx));
    server.say(gone("far"));
    poke(&session, cx);
    assert_eq!(focused(cx).as_deref(), Some("button:Close pinned messages"));
    assert!(
        outline(cx).contains("No pinned messages"),
        "{}",
        outline(cx)
    );
}
