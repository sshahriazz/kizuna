//! A message's actions by the pointer (batch 1a; docs/04 §9.6 "Hover toolbar", §9.9),
//! headless: the toolbar's tools do what their keys do; right-click opens the actions, where
//! what you can't do shows disabled and Save, Copy text and View profile work; yours that failed
//! to send has its own menu (Retry sending, Delete); the toolbar, drawn over the row above,
//! keeps its own row hovered and not that one, and lets go when the pointer leaves it, when its
//! message is deleted, or when the list moves under it.

#![allow(clippy::unwrap_used)]

mod message_world;
mod support;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{ApiError, BackendError, ErrorCode, MessageGone};
use kizuna_client_view::composer::Mode;
use kizuna_session::{Command, Event, MessagingCommand, Push};
use message_world::{
    MINUTE, click, composer_mode, focus_list, focused_at, message, newest, point_at, row_at,
    screen, toolbar_shows,
};
use support::world::{id, shell};
use support::{NOW_MS, find, poke, snapshot};

/// Right-clicks at `at`.
fn right_click(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

/// Focus in the main composer (the keyboard's place shows no toolbar then).
fn focus_composer(
    view: &gpui::Entity<kizuna_desktop::app_view::AppView>,
    cx: &mut VisualTestContext,
) {
    let shell = shell(view, cx);
    cx.update(|window, cx| {
        let composer = shell.read(cx).composer().clone();
        composer.update(cx, |c, cx| c.focus(window, cx));
    });
    cx.run_until_parked();
}

/// The row the list holds hovered for its toolbar, if any, counted up from the newest.
fn held(
    view: &gpui::Entity<kizuna_desktop::app_view::AppView>,
    cx: &mut VisualTestContext,
) -> Option<usize> {
    let screen = screen(view, cx);
    let newest = newest(view, cx);
    cx.update(|_, cx| {
        let list = screen.read(cx).list().read(cx);
        list.held_hover().map(|p| newest - p)
    })
}

#[gpui::test]
fn the_toolbars_tools_do_what_their_keys_do(cx: &mut TestAppContext) {
    let (view, server, session, cx) = focused_at(0, cx);
    // The pointer rests on yours (focus alone shows no toolbar until the keyboard moves).
    point_at(row_at(&view, 0, cx).center(), cx);
    click("tool-edit", cx);
    assert_eq!(composer_mode(&view, cx), Mode::Edit(id("m3")), "Edit");
    focus_list(&view, cx);
    click("tool-reply", cx);
    assert_eq!(composer_mode(&view, cx), Mode::Reply(id("m3")), "Reply");

    focus_list(&view, cx);
    click("tool-more", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "MenuItem", |l| l.starts_with("Copy text")).is_some(),
        "More actions opens the menu:\n{}",
        tree.root.outline()
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    focus_list(&view, cx);
    point_at(row_at(&view, 0, cx).center(), cx);
    click("tool-react", cx);
    click("quick-1", cx);
    poke(&session, cx);
    assert!(
        server
            .sent(|c| matches!(
                c,
                Command::Messaging(MessagingCommand::AddReaction { emoji, .. }) if emoji == "❤️"
            ))
            .is_some(),
        "a quick reaction by the pointer"
    );

    // Aiko's has a thread: its tool opens it.
    focus_list(&view, cx);
    cx.simulate_keystrokes("up up");
    point_at(row_at(&view, 2, cx).center(), cx);
    click("tool-thread", cx);
    let shell = shell(&view, cx);
    let shown = shell.read_with(cx, |s, cx| {
        s.thread_panel().map(|p| p.read(cx).thread().thread)
    });
    assert_eq!(shown, Some(id("thread")));
}

#[gpui::test]
fn right_click_opens_the_actions_where_save_copy_and_profile_work(cx: &mut TestAppContext) {
    let (view, server, session, cx) = focused_at(0, cx);
    focus_composer(&view, cx);
    let mateo = row_at(&view, 1, cx).center();
    right_click(mateo, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for name in ["Edit", "Delete message"] {
        let item = find(&tree, "MenuItem", |l| l.starts_with(name))
            .unwrap_or_else(|| panic!("{name} shows, disabled:\n{outline}"));
        assert!(!item.clickable, "{name}: not yours, disabled");
    }

    click("message-save", cx);
    poke(&session, cx);
    assert!(
        server
            .sent(|c| matches!(c, Command::Messaging(MessagingCommand::SetSaved(_))))
            .is_some(),
        "Save for later"
    );

    right_click(mateo, cx);
    click("message-copy", cx);
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("Who reviews them?"), "Copy text");

    // A context menu stands as tall as the window allows: nothing below the fold, View
    // profile clicked where it shows.
    right_click(mateo, cx);
    let panel = cx.debug_bounds("menu-panel").expect("the menu shows");
    let delete = cx.debug_bounds("message-delete").expect("Delete shows");
    assert!(
        delete.bottom() <= panel.bottom(),
        "the whole menu shows: {delete:?} in {panel:?}"
    );
    click("message-profile", cx);
    let people = shell(&view, cx).read_with(cx, |s, _| s.people().clone());
    assert!(
        people.read_with(cx, |p, _| p.card().is_some()),
        "View profile opens Mateo's"
    );
}

#[gpui::test]
fn yours_that_failed_has_retry_and_delete(cx: &mut TestAppContext) {
    let (view, server, session, cx) = focused_at(0, cx);
    focus_composer(&view, cx);
    cx.simulate_input("Oops");
    cx.simulate_keystrokes("enter");
    poke(&session, cx);
    let sending =
        |c: &Command| matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }));
    let fail = |server: &support::TestServer| {
        let sent = server.sent(sending).expect("sent");
        let error = ApiError::new(ErrorCode::Conflict, "The server couldn't take it.");
        server.say(Event::Reply(sent, Err(BackendError::Api(error))));
    };
    fail(&server);
    poke(&session, cx);
    let failed = row_at(&view, 0, cx).center();
    right_click(failed, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "MenuItem", |l| l.starts_with("Retry sending")).is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "MenuItem", |l| l.starts_with("Copy text")).is_none(),
        "nothing else acts on it before the server has it:\n{outline}"
    );
    click("message-retry", cx);
    poke(&session, cx);
    assert!(
        find(&snapshot(cx), "ListItem", |l| l.contains("Oops, sending")).is_some(),
        "sent again"
    );

    fail(&server);
    poke(&session, cx);
    let total = |cx: &mut VisualTestContext| {
        let screen = screen(&view, cx);
        cx.update(|_, cx| screen.read(cx).list().read(cx).total())
    };
    let before = total(cx);
    right_click(failed, cx);
    click("message-discard", cx);
    poke(&session, cx);
    assert_eq!(total(cx), before - 1, "deleted");
}

#[gpui::test]
fn the_toolbar_holds_its_row_until_left_deleted_or_moved(cx: &mut TestAppContext) {
    let (view, server, session, cx) = focused_at(0, cx);
    focus_composer(&view, cx);
    let mateo = row_at(&view, 1, cx);
    point_at(mateo.center(), cx);
    assert!(toolbar_shows(cx), "under the pointer");
    let bar = cx.debug_bounds("message-toolbar").unwrap();
    assert!(bar.top() < mateo.top(), "over the plate's top edge");

    // Onto the toolbar's part over Aiko's row: Mateo's stays hovered, Aiko's isn't.
    let over_above = gpui::point(bar.center().x, bar.top() + gpui::px(2.0));
    point_at(over_above, cx);
    assert_eq!(held(&view, cx), Some(1));
    let tree = snapshot(cx);
    let bars = tree
        .root
        .walk()
        .into_iter()
        .filter(|(_, n)| n.role == "Toolbar" && n.label.as_deref() == Some("Message actions"))
        .count();
    assert_eq!(bars, 1, "one toolbar: Mateo's");

    // Left: let go.
    point_at(gpui::point(gpui::px(5.0), gpui::px(5.0)), cx);
    assert_eq!(held(&view, cx), None, "left");

    // Deleted while held: let go, and the next row hovered shows its own toolbar.
    point_at(mateo.center(), cx);
    point_at(over_above, cx);
    assert_eq!(held(&view, cx), Some(1));
    server.say(Event::Pushed(Push::MessageDeleted(MessageGone {
        channel: id("general"),
        message: id("m2"),
    })));
    poke(&session, cx);
    assert_eq!(held(&view, cx), None, "deleted");
    let mine = row_at(&view, 0, cx);
    point_at(mine.center(), cx);
    let bar = cx.debug_bounds("message-toolbar").expect("its toolbar");
    assert!(
        bar.bottom() > mine.top() && bar.top() < mine.top(),
        "over yours now"
    );

    // A row arriving moves the list under the toolbar: let go.
    point_at(gpui::point(bar.center().x, bar.top() + gpui::px(2.0)), cx);
    assert_eq!(held(&view, cx), Some(0));
    let new = message("m4", 4, id("aiko"), "Thanks!", NOW_MS - MINUTE);
    server.say(Event::Pushed(Push::MessagePosted(Box::new(new), None)));
    poke(&session, cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let held_now = held(&view, cx);
    assert!(
        held_now.is_none() || held_now == Some(1),
        "the hold goes or stays on its own row: {held_now:?}"
    );
}
