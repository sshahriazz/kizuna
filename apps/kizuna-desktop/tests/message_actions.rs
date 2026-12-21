//! A message's actions (batch 1a; docs/04 §9.6 "Hover toolbar", §9.9, §11.2), headless: the
//! hover toolbar shows at the keyboard's place in the focused list and under the pointer; R
//! and E put the composer in reply and edit mode; Enter opens the actions menu (Copy link, Mark
//! unread and Forward there, disabled: coming soon); P pins; Delete asks, then deletes; + opens
//! the quick reactions; T opens the thread under a message or starts one; → goes into the
//! reactions bar, where a chip asks who reacted once and names them; Esc goes back to the
//! composer.

#![allow(clippy::unwrap_used)]

mod message_world;
mod support;

use gpui::{Focusable as _, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{ApiError, BackendError, ErrorCode, Reactors, Status, Thread};
use kizuna_client_view::composer::Mode;
use kizuna_session::{
    Command, ConversationCommand, ConversationReply, Event, MessagingCommand, MessagingReply, Reply,
};
use message_world::{ada, composer_mode, focused_at, screen, toolbar_shows};
use support::world::{connected, id, shell};
use support::{NOW_MS, activate, find, poke, snapshot};

#[gpui::test]
fn the_toolbar_shows_at_the_keyboards_place_and_under_the_pointer(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = focused_at(0, cx);
    // Focus alone (a click into the list) lights nothing: the keyboard's place shows, with its
    // toolbar, once the keyboard moves (docs/04 §9.6 "Keyboard place", §11.2).
    assert!(!toolbar_shows(cx), "not before the keyboard moves");
    cx.simulate_keystrokes("down");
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
    // As in v1: what you can't do with Mateo's shows, disabled.
    for name in ["Edit", "Delete message"] {
        let item = find(&tree, "MenuItem", |l| l.starts_with(name))
            .unwrap_or_else(|| panic!("{name}:\n{outline}"));
        assert!(!item.clickable, "{name}: not yours");
    }
}

#[gpui::test]
fn shift_f10_and_the_menu_key_open_the_actions(cx: &mut TestAppContext) {
    let (view, _server, _session, cx) = focused_at(1, cx);
    let menu_open = |cx: &mut gpui::VisualTestContext| {
        find(&snapshot(cx), "MenuItem", |l| l.starts_with("Copy text")).is_some()
    };
    cx.simulate_keystrokes("shift-f10");
    assert!(menu_open(cx), "Shift+F10");
    // The menu's row keeps its toolbar while the menu is open.
    assert!(toolbar_shows(cx), "its toolbar stays");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    message_world::focus_list(&view, cx);
    if cfg!(target_os = "macos") {
        // macOS keyboards have no Menu key: its action, as the key sends it elsewhere.
        cx.dispatch_action(kizuna_ui_kit::OpenContextMenu);
    } else {
        cx.simulate_keystrokes("menu");
    }
    assert!(menu_open(cx), "the Menu key");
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

#[gpui::test]
fn who_reacted_that_failed_is_asked_again_once_the_connection_is_back(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = focused_at(2, cx);
    let asking = |c: &Command| matches!(c, Command::Messaging(MessagingCommand::FetchReactions(_)));
    let chip = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        poke(&session, cx);
        cx.simulate_keystrokes("left");
        poke(&session, cx);
    };
    chip(cx);
    let asked = server.sent(asking).expect("who reacted is asked");
    let error = ApiError::new(ErrorCode::Conflict, "The server couldn't take it.");
    server.say(Event::Reply(asked, Err(BackendError::Api(error))));
    poke(&session, cx);
    chip(cx);
    assert_eq!(
        server.all_sent(asking).len(),
        1,
        "a failed fetch isn't sent again"
    );

    // The connection drops and comes back: it is asked again.
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    chip(cx);
    assert_eq!(server.all_sent(asking).len(), 2, "asked again once back");
}
