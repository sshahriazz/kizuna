//! A message's actions in a thread (batch 1a; docs/04 §9.6, §9.9, §11.2), headless: a reply's
//! Reply and Edit go to the thread's composer, as Esc does; the thread's root has the row's
//! toolbar, menu and keys as v1's did, its Reply and its Edit (yours, in the thread's channel)
//! going to the thread's composer, as in v1's thread pane.

#![allow(clippy::unwrap_used)]

mod message_world;
mod support;

use gpui::{Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::Thread;
use kizuna_client_view::composer::Mode;
use kizuna_feature_messaging::ChannelScreen;
use kizuna_session::{
    Command, ConversationCommand, ConversationReply, Event, History, MessagingCommand,
    MessagingReply, Reply,
};
use message_world::{
    ada, composer_mode, focused_at, in_composer, open_thread, thread_composer, toolbar_shows,
};
use support::world::{id, shell};
use support::{NOW_MS, find, poke, snapshot};

fn focus_replies(replies: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let list = replies.read(cx).list().focus_handle(cx);
        window.focus(&list, cx);
    });
    cx.run_until_parked();
}

fn focus_root(replies: &gpui::Entity<ChannelScreen>, cx: &mut VisualTestContext) {
    replies.update_in(cx, |s, window, cx| s.focus_root(window, cx));
    cx.run_until_parked();
}

fn thread_mode(
    view: &gpui::Entity<kizuna_desktop::app_view::AppView>,
    cx: &mut VisualTestContext,
) -> Mode {
    let composer = thread_composer(view, cx);
    composer.read_with(cx, |c, _| c.mode())
}

#[gpui::test]
fn a_replys_reply_and_edit_go_to_the_threads_composer(cx: &mut TestAppContext) {
    let (view, _server, _session, replies, cx) = open_thread(cx);
    focus_replies(&replies, cx);
    // The newest reply is yours.
    cx.simulate_keystrokes("e");
    assert_eq!(thread_mode(&view, cx), Mode::Edit(id("r2")));
    assert_eq!(composer_mode(&view, cx), Mode::Write, "not the main one");

    focus_replies(&replies, cx);
    cx.simulate_keystrokes("up r");
    assert_eq!(thread_mode(&view, cx), Mode::Reply(id("r1")));

    focus_replies(&replies, cx);
    cx.simulate_keystrokes("escape");
    let composer = thread_composer(&view, cx);
    assert!(in_composer(&composer, cx), "Esc: the thread's composer");
}

#[gpui::test]
fn the_root_has_the_toolbar_menu_and_keys(cx: &mut TestAppContext) {
    let (view, server, session, replies, cx) = open_thread(cx);
    focus_root(&replies, cx);
    assert!(toolbar_shows(cx), "focused: its toolbar");
    assert!(
        cx.debug_bounds("tool-thread").is_none(),
        "threads don't nest"
    );

    cx.simulate_keystrokes("enter");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "MenuItem", |l| l.starts_with("Copy text")).is_some(),
        "Enter: its actions:\n{outline}"
    );
    assert!(
        find(&tree, "MenuItem", |l| l.starts_with("Reply in thread")).is_none(),
        "{outline}"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    focus_root(&replies, cx);
    cx.simulate_keystrokes("p");
    poke(&session, cx);
    let pinned = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::PinMessage { .. })))
        .and_then(|asked| server.command(asked));
    assert!(
        matches!(
            pinned,
            Some(Command::Messaging(MessagingCommand::PinMessage { channel, .. }))
                if channel == id("general")
        ),
        "P pins it in its own channel: {pinned:?}"
    );

    // Right-click: its menu too.
    let root = cx.debug_bounds("thread-root").expect("the root").center();
    cx.simulate_mouse_down(root, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(root, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert!(
        find(&snapshot(cx), "MenuItem", |l| l.starts_with("Copy text")).is_some(),
        "right-click"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    // Reply: the thread's composer, as it is.
    focus_root(&replies, cx);
    cx.simulate_keystrokes("r");
    let composer = thread_composer(&view, cx);
    assert!(in_composer(&composer, cx), "R: the thread's composer");
    assert_eq!(thread_mode(&view, cx), Mode::Write);

    // Under the pointer: its toolbar.
    focus_root(&replies, cx);
    let shell = shell(&view, cx);
    cx.update(|window, cx| {
        let main = shell.read(cx).composer().clone();
        main.update(cx, |c, cx| c.focus(window, cx));
    });
    cx.run_until_parked();
    assert!(!toolbar_shows(cx), "neither focused nor hovered");
    cx.simulate_mouse_move(root, None, Modifiers::default());
    assert!(toolbar_shows(cx), "hovered");
}

#[gpui::test]
fn editing_your_root_goes_to_the_threads_composer(cx: &mut TestAppContext) {
    // A thread started on yours.
    let (view, server, session, cx) = focused_at(0, cx);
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
        id: id("mine"),
        channel: id("general"),
        root: Some(id("m3")),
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
    if let Some(asked) = server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::FetchHistory { channel, .. }) if *channel == id("mine")
        )
    }) {
        let empty = History {
            messages: Vec::new(),
            more_before: false,
            more_after: false,
            last_seq: 0,
            quoted: Vec::new(),
            threads: Vec::new(),
            saved: Vec::new(),
            followed: Vec::new(),
        };
        server.say(Event::Reply(
            asked,
            Ok(Reply::Messaging(MessagingReply::History(empty))),
        ));
        poke(&session, cx);
    }
    let shell = shell(&view, cx);
    let replies = shell
        .read_with(cx, |s, _| s.thread_panel().cloned())
        .expect("the thread shows")
        .read_with(cx, |p, _| p.replies().clone())
        .downcast::<ChannelScreen>()
        .unwrap();
    focus_root(&replies, cx);
    cx.simulate_keystrokes("e");
    cx.run_until_parked();
    assert_eq!(
        thread_mode(&view, cx),
        Mode::Edit(id("m3")),
        "the thread's composer"
    );
    assert_eq!(composer_mode(&view, cx), Mode::Write, "not the main one");
    let thread = thread_composer(&view, cx);
    assert!(in_composer(&thread, cx), "focused");
    // Saved, the edit goes to the root's channel, not the thread's.
    cx.simulate_input(" again");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let edit = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::EditMessage { .. })))
        .and_then(|asked| server.command(asked));
    let Some(Command::Messaging(MessagingCommand::EditMessage {
        channel, message, ..
    })) = edit
    else {
        panic!("the edit went")
    };
    assert_eq!((channel, message), (id("general"), id("m3")));
    assert_eq!(thread_mode(&view, cx), Mode::Write);
}
