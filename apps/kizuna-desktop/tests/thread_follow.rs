//! The thread panel's Follow toggle (batch 2; G107), headless: pressed while you follow the
//! thread, from the threads inbox's row or from the page of history that carried its summary
//! (`History.followed`: a summary's root not listed isn't followed); pressing it follows the
//! thread or stops, both ways, as the server answers.

#![allow(clippy::unwrap_used)]

mod message_world;
mod support;
mod threads_world;

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::ThreadFollowing;
use kizuna_session::{Command, ConversationCommand, ConversationReply, Event, Reply, Session};
use message_world::open_thread;
use support::world::{id, shell, shell_window};
use support::{TestServer, find, poke, snapshot};

/// Whether the header's toggle shows, and whether it is pressed.
fn toggle(cx: &mut VisualTestContext) -> Option<bool> {
    let tree = snapshot(cx);
    let follow = find(&tree, "Button", |l| l == "Follow thread")?;
    Some(follow.states.iter().any(|s| s == "toggled true"))
}

/// Presses the toggle; the command it sent (following or not), answered as the server does.
fn press(server: &TestServer, session: &gpui::Entity<Session>, cx: &mut VisualTestContext) -> bool {
    let button = cx.debug_bounds("thread-follow").expect("the toggle");
    let before = server.all_sent(is_follow).len();
    cx.simulate_click(button.center(), Modifiers::none());
    poke(session, cx);
    let sent = server.all_sent(is_follow);
    assert_eq!(sent.len(), before + 1, "one command per press");
    let asked = *sent.last().unwrap();
    let Some(Command::Conversation(ConversationCommand::SetThreadFollowing { thread, following })) =
        server.command(asked)
    else {
        panic!("set following")
    };
    assert_eq!(thread, id("thread"));
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::ThreadFollowing(
            ThreadFollowing { thread, following },
        ))),
    ));
    poke(session, cx);
    following
}

fn is_follow(c: &Command) -> bool {
    matches!(
        c,
        Command::Conversation(ConversationCommand::SetThreadFollowing { .. })
    )
}

#[gpui::test]
fn a_thread_opened_from_its_summary_follows_and_stops(cx: &mut TestAppContext) {
    // Aiko's message's thread: its page carried the summary, and you don't follow it.
    let (_view, server, session, _replies, cx) = open_thread(cx);
    assert_eq!(toggle(cx), Some(false), "shown, not pressed");
    assert!(press(&server, &session, cx), "follows it");
    assert_eq!(toggle(cx), Some(true), "pressed");
    assert!(!press(&server, &session, cx), "stops following it");
    assert_eq!(toggle(cx), Some(false), "not pressed again");
}

#[gpui::test]
fn follow_thread_follows_it_or_stops(cx: &mut TestAppContext) {
    // A thread you follow ("plan", from the threads inbox).
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    threads_world::people(&server, &session, cx);
    threads_world::open_plan(&server, &session, cx);
    assert_eq!(toggle(cx), Some(true), "pressed while you follow it");
    let shell = shell(&view, cx);
    assert!(shell.read_with(cx, |s, _| s.thread_panel().is_some()));
    let button = cx.debug_bounds("thread-follow").expect("the toggle");
    cx.simulate_click(button.center(), Modifiers::none());
    poke(&session, cx);
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::SetThreadFollowing {
                    following: false,
                    ..
                })
            )
        })
        .and_then(|asked| server.command(asked));
    assert!(
        matches!(
            asked,
            Some(Command::Conversation(ConversationCommand::SetThreadFollowing { thread, .. }))
                if thread == id("plan")
        ),
        "stops following it: {asked:?}"
    );
}
