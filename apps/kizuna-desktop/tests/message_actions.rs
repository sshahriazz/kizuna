//! A message's actions (batch 1a; docs/04 §9.6 "Hover toolbar", §9.9, §11.2), headless: the
//! hover toolbar shows at the keyboard's place in the focused list and under the pointer; R
//! and E put the composer in reply and edit mode; Enter opens the actions menu (Copy link, Mark
//! unread and Forward there, disabled: coming soon); P pins; Delete asks, then deletes; + opens
//! the quick reactions; T opens the thread under a message or starts one; → goes into the
//! reactions bar, where a chip asks who reacted once and names them; Esc goes back to the
//! composer.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Body, ReactionCount, Reactors, Thread, ThreadSummary};
use kizuna_client_view::composer::Mode;
use kizuna_desktop::app_view::AppView;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{
    ChatMessage, Command, ConversationCommand, ConversationReply, Event, History, IdentityCommand,
    IdentityReply, MessageKind, MessagingCommand, MessagingReply, PersonId, Profile, Reply,
    Session,
};
use support::world::{id, shell, shell_window};
use support::{NOW_MS, TestServer, activate, find, poke, snapshot};

const MINUTE: i64 = 60_000;

/// Ada, the signed-in person (`support::signed_in`).
fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

fn message(name: &str, seq: u64, author: PersonId, words: &str, at_ms: i64) -> ChatMessage {
    let kind = MessageKind::Text(Body::plain(words));
    ChatMessage::new(id("general"), id(name), seq, author, kind, at_ms)
}

/// #general: Aiko's message with a thread and two reactions (yours among the 👍), Mateo's
/// with none, and yours last.
fn history() -> History {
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
    }
}

fn profiles() -> Vec<Profile> {
    vec![
        Profile::new(ada(), "ada", "Ada"),
        Profile::new(id("aiko"), "aiko", "Aiko"),
        Profile::new(id("mateo"), "mateo", "Mateo"),
    ]
}

/// The server answers #general's first page and who its people are.
fn answer(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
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

fn screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<ChannelScreen> {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).channel_screen(cx))
        .expect("a channel is open")
}

/// #general open with its page in, and the list focused at its newest message (yours); `up`
/// more presses move the keyboard's place up.
fn focused_at(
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

fn composer_mode(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Mode {
    let shell = shell(view, cx);
    cx.update(|_, cx| shell.read(cx).composer().read(cx).mode())
}

fn toolbar_shows(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds("message-toolbar").is_some()
}

#[gpui::test]
fn the_toolbar_shows_at_the_keyboards_place_and_under_the_pointer(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = focused_at(0, cx);
    assert!(
        toolbar_shows(cx),
        "at the keyboard's place in the focused list"
    );
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Toolbar", |l| l == "Message actions").is_some(),
        "{}",
        tree.root.outline()
    );

    // The list loses focus: gone, until the pointer rests on a message.
    let screen = screen(&view, cx);
    let at = cx
        .update(|_, cx| screen.read(cx).list().read(cx).active_bounds())
        .expect("drawn");
    let shell = shell(&view, cx);
    cx.update(|window, cx| {
        let composer = shell.read(cx).composer().clone();
        composer.update(cx, |c, cx| c.focus(window, cx));
    });
    cx.run_until_parked();
    assert!(
        !toolbar_shows(cx),
        "no toolbar without the pointer or the keyboard"
    );
    cx.simulate_mouse_move(at.center(), None, gpui::Modifiers::default());
    assert!(toolbar_shows(cx), "under the pointer");
}

#[gpui::test]
fn r_replies_and_e_edits_in_the_composer_and_esc_goes_back_to_it(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = focused_at(0, cx);
    cx.simulate_keystrokes("e");
    assert_eq!(
        composer_mode(&view, cx),
        Mode::Edit(id("m3")),
        "E edits yours"
    );

    let screen = screen(&view, cx);
    cx.update(|window, cx| {
        let list = screen.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.simulate_keystrokes("up");
    cx.simulate_keystrokes("r");
    assert_eq!(composer_mode(&view, cx), Mode::Reply(id("m2")), "R replies");

    cx.update(|window, cx| {
        let list = screen.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.simulate_keystrokes("escape");
    let shell = shell(&view, cx);
    let in_composer = cx.update(|window, cx| {
        let composer = shell.read(cx).composer().clone();
        composer.read(cx).focus_handle(cx).is_focused(window)
    });
    assert!(in_composer, "Esc goes back to the composer");
}

#[gpui::test]
fn enter_opens_the_actions_with_the_coming_soon_ones_disabled(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = focused_at(1, cx);
    activate(cx, "enter");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for name in [
        "Reply",
        "Reply in thread",
        "Pin to channel",
        "Save for later",
        "Copy text",
    ] {
        assert!(
            find(&tree, "MenuItem", |l| l.starts_with(name)).is_some(),
            "{name}:\n{outline}"
        );
    }
    let copy = find(&tree, "MenuItem", |l| l.starts_with("Copy text")).expect("Copy text");
    assert!(copy.clickable, "Copy text works");
    for name in ["Copy link", "Mark unread", "Forward"] {
        let item = find(&tree, "MenuItem", |l| l.starts_with(name)).expect(name);
        assert!(!item.clickable, "{name}: disabled, coming soon");
    }
    assert!(
        find(&tree, "MenuItem", |l| l.starts_with("Delete message")).is_none(),
        "Mateo's message isn't yours to delete:\n{outline}"
    );
}

#[gpui::test]
fn p_pins_and_delete_asks_first(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = focused_at(0, cx);
    cx.simulate_keystrokes("p");
    poke(&session, cx);
    assert!(
        server
            .sent(|c| matches!(c, Command::Messaging(MessagingCommand::PinMessage { .. })))
            .is_some(),
        "P pins"
    );

    cx.simulate_keystrokes("delete");
    let tree = snapshot(cx);
    assert!(
        find(&tree, "AlertDialog", |l| l == "Delete this message?").is_some()
            || find(&tree, "Dialog", |l| l == "Delete this message?").is_some(),
        "asked first:\n{}",
        tree.root.outline()
    );
    let deleting = |c: &Command| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::DeleteMessage { .. })
        )
    };
    assert!(
        server.sent(deleting).is_none(),
        "nothing deleted before the answer"
    );
    activate(cx, "tab");
    activate(cx, "enter");
    poke(&session, cx);
    assert!(server.sent(deleting).is_some(), "deleted once confirmed");
}

#[gpui::test]
fn plus_opens_the_quick_reactions(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = focused_at(1, cx);
    cx.simulate_keystrokes("+");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for name in ["Thumbs up", "Heart", "Fire", "More emoji…"] {
        assert!(
            find(&tree, "MenuItem", |l| l.starts_with(name)).is_some(),
            "{name}:\n{outline}"
        );
    }
    activate(cx, "enter");
    poke(&session, cx);
    assert!(
        server
            .sent(|c| matches!(
                c,
                Command::Messaging(MessagingCommand::AddReaction { emoji, .. }) if emoji == "👍"
            ))
            .is_some(),
        "the first quick reaction added"
    );
}

#[gpui::test]
fn t_opens_the_thread_or_starts_one(cx: &mut TestAppContext) {
    let (view, server, session, cx) = focused_at(2, cx);
    let shell = shell(&view, cx);
    cx.simulate_keystrokes("t");
    let shown = shell.read_with(cx, |s, cx| {
        s.thread_panel().map(|p| p.read(cx).thread().thread)
    });
    assert_eq!(shown, Some(id("thread")), "Aiko's thread opens");

    // Mateo's has none: one is started, and opens once the server has it.
    let screen = screen(&view, cx);
    cx.update(|window, cx| {
        let list = screen.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("t");
    poke(&session, cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::CreateThread { .. })
            )
        })
        .expect("a thread is started");
    let thread = Thread {
        id: id("new-thread"),
        channel: id("general"),
        root: Some(id("m2")),
        workspace: None,
        created_by: Some(ada()),
        created_at_ms: NOW_MS,
        following: true,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::Thread(thread))),
    ));
    poke(&session, cx);
    let shown = shell.read_with(cx, |s, cx| {
        s.thread_panel().map(|p| p.read(cx).thread().thread)
    });
    assert_eq!(shown, Some(id("new-thread")), "the new thread opens");
}

#[gpui::test]
fn a_chip_asks_who_reacted_once_and_names_them(cx: &mut TestAppContext) {
    let (view, server, session, cx) = focused_at(2, cx);
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    poke(&session, cx);
    let asking = |c: &Command| matches!(c, Command::Messaging(MessagingCommand::FetchReactions(_)));
    let asked = server
        .sent(asking)
        .expect("→ focused the chip: who reacted is asked");
    let page = Reactors {
        people: vec![id("aiko"), ada()],
        more: false,
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::Reactors(page))),
    ));
    poke(&session, cx);
    let screen = screen(&view, cx);
    let said = screen.read_with(cx, |s, _| s.who_reacted_said(id("m1"), "👍"));
    let (tooltip, description) = said.expect("who reacted is known");
    // The tooltip names the emoji by its shortcode, the description by its name.
    assert!(
        tooltip.starts_with("Aiko and you reacted with :"),
        "{tooltip}"
    );
    assert!(tooltip.ends_with(':'), "{tooltip}");
    assert_eq!(description.as_ref(), "Aiko and you reacted with thumbs up");
    cx.simulate_keystrokes("left");
    poke(&session, cx);
    assert_eq!(server.all_sent(asking).len(), 1, "asked once");
}
