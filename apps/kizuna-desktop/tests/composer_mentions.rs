//! Who `@` offers in the composer (G42), headless: the workspace's members, found by the server
//! with few requests however fast you type and however many people there are; who is known here
//! while offline, and the list says why there are no more; roles, @here and @channel where you
//! may use them; and the `:` emoji list (G43).

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;

use std::time::Duration;

use composer_world::{Desk, is_send, open};
use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::body::Mention;
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, BackendError, Body, DirectoryCommand, DirectoryReply, Member,
    MemberPage, Role, Roles,
};
use kizuna_client_view::composer::words;
use kizuna_session::{Command, Event, MessagingCommand};
use support::world::id;
use support::{baseline, snapshot, wait};

/// Past the pause in typing after which a search goes (`delay-search`).
const PAUSE: Duration = Duration::from_millis(300);

fn is_find(c: &Command) -> bool {
    matches!(c, Command::Directory(DirectoryCommand::FetchMembers(_)))
}

fn is_roles(c: &Command) -> bool {
    matches!(c, Command::Access(AccessCommand::FetchRoles { .. }))
}

/// The words each search asked for.
fn asked(desk: &Desk) -> Vec<String> {
    let query = |c| match c {
        Command::Directory(DirectoryCommand::FetchMembers(q)) => Some(q.query),
        _ => None,
    };
    desk.commands(is_find)
        .into_iter()
        .filter_map(query)
        .collect()
}

fn member(username: &str, name: &str) -> Member {
    Member {
        person: id(username),
        username: username.into(),
        display_name: name.into(),
        nickname: String::new(),
        joined_at_ms: 0,
        roles: Vec::new(),
        role_until_ms: None,
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

/// Whom `text` mentions, as the server reads it.
fn named(text: &str) -> Vec<Mention> {
    Body::plain(text).form().mentions().copied().collect()
}

/// The server answers the last search with `people`, of `total`.
fn found(desk: &Desk, people: &[(&str, &str)], total: u32, cx: &mut VisualTestContext) {
    let page = MemberPage {
        members: people.iter().map(|(u, n)| member(u, n)).collect(),
        total,
        groups: Vec::new(),
    };
    desk.answer(is_find, DirectoryReply::Members(page), cx);
}

fn role(name: &str, mentionable: bool) -> Role {
    Role {
        id: id(name),
        workspace: id("acme"),
        name: name.into(),
        colour: None,
        position: 1,
        is_base: false,
        hoist: false,
        mentionable,
        member_count: 12,
    }
}

fn roles(desk: &Desk, cx: &mut VisualTestContext) {
    let roles = Roles {
        workspace: id("acme"),
        roles: vec![role("Designers", true), role("Admins", false)],
        grants: Vec::new(),
        my_position: 0,
    };
    desk.answer(is_roles, AccessReply::Roles(roles), cx);
}

#[gpui::test]
fn a_member_nobody_here_knows_is_found_and_mentioned(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    assert!(
        desk.commands(is_find).is_empty(),
        "nothing asked before `@`"
    );
    cx.simulate_input("@zo");
    wait(PAUSE, cx);
    assert!(desk.options(cx).is_empty());
    found(&desk, &[("zoe", "Zoe Baker")], 1, cx);
    assert_eq!(desk.options(cx), [">Zoe Baker"]);
    cx.simulate_keystrokes("enter");
    assert!(desk.sends().is_empty(), "Enter picked her");
    cx.simulate_input("hi");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = desk.sends();
    let [Command::Messaging(MessagingCommand::SendMessage { text, .. })] = &sent[..] else {
        panic!("one message: {sent:?}")
    };
    assert_eq!(named(text), [Mention::Person(id("zoe"))]);
}

#[gpui::test]
fn a_name_typed_among_fifty_thousand_asks_once(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("@meiche");
    assert!(asked(&desk).is_empty(), "a pause in the typing first");
    wait(PAUSE, cx);
    assert_eq!(asked(&desk), ["meiche"]);
    // Typed on, and paused, before the answer: one on its way at a time.
    cx.simulate_input("nn");
    wait(PAUSE, cx);
    cx.simulate_keystrokes("backspace");
    wait(PAUSE, cx);
    assert_eq!(asked(&desk).len(), 1);
    found(&desk, &[("p1", "Meiche Orr")], 50_000, cx);
    assert_eq!(asked(&desk), ["meiche", "meichen"], "what is there now");
    found(&desk, &[("meichen", "Mei Chen")], 1, cx);
    assert_eq!(desk.options(cx), [">Mei Chen"]);
    // It held every match: typing on asks nothing.
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("n");
    wait(PAUSE, cx);
    assert_eq!(desk.options(cx), [">Mei Chen"]);
    assert_eq!(asked(&desk).len(), 2);
    assert_eq!(desk.commands(is_roles).len(), 1, "the roles once");
}

#[gpui::test]
fn offline_the_people_known_here_are_offered_and_the_list_says_why(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    desk.offline(cx);
    cx.simulate_input("@ai");
    assert_eq!(desk.options(cx), [">Aiko Tanaka"]);
    cx.simulate_input("z");
    assert!(desk.options(cx).is_empty());
    assert!(drawn(words::MEMBERS_OFFLINE, &desk, cx));
    assert!(desk.commands(is_find).is_empty(), "nothing asked offline");
    // Back: what is being typed is asked for.
    desk.online(cx);
    cx.simulate_input("o");
    wait(PAUSE, cx);
    assert_eq!(asked(&desk).last().map(String::as_str), Some("aizo"));
}

/// Whether the open `@` list, with no one in it, says `words`.
fn drawn(words: &str, desk: &Desk, cx: &mut VisualTestContext) -> bool {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the tree is on");
    desk.options(cx).is_empty() && json.contains(words)
}

#[gpui::test]
fn a_search_the_server_refuses_says_so_and_isnt_repeated(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("@");
    wait(PAUSE, cx);
    let asked_id = desk.server.sent(is_find).unwrap();
    desk.say(Event::Reply(asked_id, Err(BackendError::NotUnderstood)), cx);
    assert_eq!(desk.options(cx), [">Aiko Tanaka"], "who is known here");
    for _ in 0..5 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(desk.commands(is_find).len(), 1);
}

#[gpui::test]
fn an_answer_after_the_channel_changed_opens_nothing(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("@zo");
    wait(PAUSE, cx);
    desk.go("design", cx);
    found(&desk, &[("zoe", "Zoe Baker")], 1, cx);
    assert!(desk.options(cx).is_empty());
    assert_eq!(desk.words(cx), "");
}

#[gpui::test]
fn here_channel_and_roles_are_offered_where_you_may_use_them(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("@");
    wait(PAUSE, cx);
    roles(&desk, cx);
    found(&desk, &[], 0, cx);
    let offered = desk.options(cx);
    assert!(
        offered.iter().any(|o| o.ends_with("Designers")),
        "{offered:?}"
    );
    for not in ["Admins", "@here", "@channel"] {
        assert!(!offered.iter().any(|o| o.ends_with(not)), "{not}");
    }
    desk.general(|c| c.can_mention_everyone = true, cx);
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("@");
    let offered = desk.options(cx);
    for each in ["Designers", "Admins", "@here", "@channel"] {
        assert!(
            offered.iter().any(|o| o.ends_with(each)),
            "{each}: {offered:?}"
        );
    }
    baseline::check("composer-mentions", &snapshot(cx).root.outline());
    cx.simulate_input("here");
    cx.simulate_keystrokes("enter enter");
    cx.run_until_parked();
    let sent = desk
        .server
        .sent(is_send)
        .and_then(|c| desk.server.command(c));
    let Some(Command::Messaging(MessagingCommand::SendMessage { text, .. })) = sent else {
        panic!("it went")
    };
    assert_eq!(named(&text), [Mention::Here]);
}

#[gpui::test]
fn the_colon_list_puts_an_emoji_in_the_message(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("done :tad");
    assert!(
        desk.options(cx)
            .first()
            .is_some_and(|o| o == ">:party-popper:")
    );
    // Esc closes the list alone: a reply being written stays one.
    cx.simulate_keystrokes("escape");
    assert!(desk.options(cx).is_empty());
    cx.simulate_input("a :party-popper:");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = desk.sends();
    let [Command::Messaging(MessagingCommand::SendMessage { text, .. })] = &sent[..] else {
        panic!("one message: {sent:?}")
    };
    assert_eq!(text.trim_end(), "done :tada 🎉");
}

#[gpui::test]
fn answers_faster_than_the_keys_still_make_one_request_a_pause(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    // Too many people for one answer to hold them all, each answer here before the next key.
    let mut answered = 0;
    let mut answer = |cx: &mut VisualTestContext| {
        while asked(&desk).len() > answered {
            answered = asked(&desk).len();
            found(&desk, &[("meichen", "Mei Chen")], 50_000, cx);
        }
    };
    for key in ["@", "m", "e", "i", "c", "h", "e", "n"] {
        cx.simulate_input(key);
        wait(Duration::from_millis(60), cx);
        answer(cx);
    }
    wait(PAUSE, cx);
    answer(cx);
    assert_eq!(asked(&desk), ["meichen"], "one, for the word typed");
}

#[gpui::test]
fn after_a_failure_the_next_search_waits(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("@a");
    wait(PAUSE, cx);
    let fail = |cx: &mut VisualTestContext| {
        let last = desk.server.sent(is_find).unwrap();
        desk.say(Event::Reply(last, Err(BackendError::NotUnderstood)), cx);
    };
    fail(cx);
    for key in ["b", "c", "d"] {
        cx.simulate_input(key);
        wait(PAUSE, cx);
    }
    assert_eq!(asked(&desk), ["a"], "not at once");
    wait(Duration::from_secs(5), cx);
    assert_eq!(asked(&desk), ["a", "abcd"], "then for what is typed now");
}

#[gpui::test]
fn enter_waits_for_the_search_and_never_gets_stuck(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_input("hi @zo");
    // Before it is asked, and while it is on its way.
    cx.simulate_keystrokes("enter");
    wait(PAUSE, cx);
    cx.simulate_keystrokes("enter tab");
    cx.run_until_parked();
    assert!(desk.sends().is_empty(), "still searching");
    assert!(desk.focused(cx), "Tab stays too");
    found(&desk, &[("zoe", "Zoe Baker")], 1, cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(desk.words(cx), "hi @Zoe Baker ", "picked");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 1);

    // No one matches: Enter sends as usual.
    cx.simulate_input("at @noon");
    wait(PAUSE, cx);
    found(&desk, &[], 0, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 2);

    // The search failed.
    cx.simulate_input("at @moon");
    wait(PAUSE, cx);
    let last = desk.server.sent(is_find).unwrap();
    desk.say(Event::Reply(last, Err(BackendError::NotUnderstood)), cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 3);

    // Esc closes the list, and Enter sends.
    wait(Duration::from_secs(5), cx);
    cx.simulate_input("at @dusk");
    cx.simulate_keystrokes("escape enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 4);

    // Offline, nothing is searched.
    desk.offline(cx);
    cx.simulate_input("at @dawn");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!desk.words(cx).contains("dawn"), "it went to the outbox");
}

#[gpui::test]
fn enter_goes_after_the_caret_moved_back_into_a_name(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    // Many match, none of them here: "noo" isn't answered by the answer to "noon".
    cx.simulate_input("at @noon");
    wait(PAUSE, cx);
    found(&desk, &[], 50_000, cx);
    cx.simulate_keystrokes("left");
    wait(PAUSE, cx);
    assert_eq!(
        asked(&desk),
        ["noon", "noo"],
        "the caret's word is asked too"
    );
    cx.simulate_keystrokes("enter");
    assert!(desk.sends().is_empty(), "on its way");
    found(&desk, &[], 0, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 1);

    // The answer never comes: held a few seconds at most.
    cx.simulate_input("at @moon");
    cx.simulate_keystrokes("left enter");
    assert_eq!(desk.sends().len(), 1);
    wait(PAUSE, cx);
    wait(Duration::from_secs(5), cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 2);
}
