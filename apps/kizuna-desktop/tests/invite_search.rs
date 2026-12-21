//! Invite people's search (G131), headless: typing asks the server only after a pause (each
//! keystroke starts it again) and Enter at once; "Searching…" shows while a search is out, and
//! once it has waited `delay-pending` the field's icon sways and "Still looking…" shows and is
//! said (D14); ↓ from the field goes into the results.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::PersonFound;
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, IdentityCommand, IdentityReply, Profile,
    Reply, Session,
};
use support::world::{id, shell_window};
use support::{TestServer, activate, find, poke, snapshot, wait};

fn tab_to(role: &str, name: &str, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        if find(&snapshot(cx), role, |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!(
        "{role} {name:?} never took focus:\n{}",
        snapshot(cx).root.outline()
    );
}

fn searches(server: &TestServer) -> usize {
    server
        .all_sent(|c| matches!(c, Command::Identity(IdentityCommand::SearchPeople { .. })))
        .len()
}

/// The invite dialog open on "acme", its links answered (none), focus in the search.
fn invite_dialog(
    cx: &mut TestAppContext,
) -> (TestServer, gpui::Entity<Session>, &mut VisualTestContext) {
    let (_view, server, session, cx) = shell_window(cx);
    tab_to("Button", "acme: workspace menu", cx);
    activate(cx, "enter");
    activate(cx, "enter");
    let fetch =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::FetchInvites { .. }));
    let asked = server.sent(fetch).expect("the links were asked for");
    let none = Reply::Directory(DirectoryReply::Invites(Vec::new()));
    server.say(Event::Reply(asked, Ok(none)));
    poke(&session, cx);
    tab_to("TextInput", "Invite by username", cx);
    (server, session, cx)
}

#[gpui::test]
fn typing_waits_for_a_pause_and_enter_asks_at_once(cx: &mut TestAppContext) {
    let (server, _session, cx) = invite_dialog(cx);
    cx.simulate_input("me");
    cx.run_until_parked();
    wait(Duration::from_millis(100), cx);
    cx.simulate_input("i");
    cx.run_until_parked();
    assert_eq!(searches(&server), 0, "nothing while typing");
    wait(Duration::from_millis(300), cx);
    assert_eq!(searches(&server), 1, "one search, for what was typed last");
    cx.simulate_input("c");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(searches(&server), 2, "Enter asks at once");
    wait(Duration::from_millis(300), cx);
    assert_eq!(
        searches(&server),
        2,
        "and the pause it cut short asks nothing"
    );
}

#[gpui::test]
fn a_slow_search_says_so_and_down_enters_the_results(cx: &mut TestAppContext) {
    let (server, session, cx) = invite_dialog(cx);
    cx.simulate_input("mei");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let shows = |line: &str, cx: &mut VisualTestContext| {
        let tree = snapshot(cx);
        tree.root
            .walk()
            .into_iter()
            .any(|(_, n)| n.label.as_deref() == Some(line))
    };
    // ("Searching…" before it is slow is the model's test: motion is zeroed here, so the
    // wait is over at once.)
    wait(Duration::from_secs(1), cx);
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("Still looking…"), "slow (D14)");
    assert!(
        shows("Still looking…", cx),
        "{}",
        snapshot(cx).root.outline()
    );
    assert!(!shows("Searching…", cx));
    let search = |c: &Command| matches!(c, Command::Identity(IdentityCommand::SearchPeople { .. }));
    let asked = server.sent(search).expect("the search went");
    let mei = PersonFound {
        profile: Profile::new(id("mei"), "mei", "Mei Chen"),
        member: false,
        invited: false,
    };
    let found = Reply::Identity(IdentityReply::People(vec![mei]));
    server.say(Event::Reply(asked, Ok(found)));
    poke(&session, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let tree = snapshot(cx);
    let list = find(&tree, "ListBox", |l| l == "People on this server");
    assert!(
        list.is_some_and(|n| n.focused),
        "↓ went into the results:\n{}",
        tree.root.outline()
    );
    activate(cx, "enter");
    assert!(find(&snapshot(cx), "Button", |l| l == "Remove Mei Chen").is_some());
}
