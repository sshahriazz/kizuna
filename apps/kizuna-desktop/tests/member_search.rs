//! Finding a member in the member list (G60), headless: a name typed is one request once the
//! typing pauses, Enter asks at once; the members shown stay until the new ones come; only the
//! latest search's answer shows, however late an older one is; a failed search says so and
//! asks again only when told; in a workspace of 5,000 a page comes only as the end nears.

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{Member, MemberGroup, MemberPage};
use kizuna_feature_people::ToggleMembers;
use kizuna_session::{
    ApiError, BackendError, Command, CommandId, DirectoryCommand, DirectoryReply, ErrorCode, Event,
    Reply, Session,
};
use people_world::{focused, member, settle, shows, wide};
use support::steps::outline;
use support::world::shell_window;
use support::{TestServer, poke, snapshot, wait};

/// Every request for the list's members.
fn asked(server: &TestServer) -> Vec<CommandId> {
    server.all_sent(|c| {
        matches!(c, Command::Directory(DirectoryCommand::FetchMembers(q)) if q.people.is_empty())
    })
}

/// What request `id` searched for.
fn query(server: &TestServer, id: CommandId) -> String {
    match server.command(id) {
        Some(Command::Directory(DirectoryCommand::FetchMembers(q))) => q.query,
        _ => panic!("not a member query"),
    }
}

fn say(
    id: CommandId,
    members: Vec<Member>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let total = u32::try_from(members.len()).unwrap();
    say_of(total, id, members, server, session, cx);
}

/// [`say`], of `total` in all.
fn say_of(
    total: u32,
    id: CommandId,
    members: Vec<Member>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let page = MemberPage {
        members,
        total,
        groups: vec![MemberGroup { role: None, total }],
    };
    let reply = Reply::Directory(DirectoryReply::Members(page));
    server.say(Event::Reply(id, Ok(reply)));
    poke(session, cx);
}

fn listed(name: &str, cx: &mut VisualTestContext) -> bool {
    shows(&snapshot(cx), "ListItem", name)
}

/// The member list open on Ada, Mateo and Lars, focus in its field.
fn open(cx: &mut TestAppContext) -> (TestServer, Entity<Session>, &mut VisualTestContext) {
    let (_view, server, session, cx) = shell_window(cx);
    wide(cx);
    cx.dispatch_action(ToggleMembers);
    settle(cx);
    let all = vec![
        member("ada", "Ada"),
        member("mateo", "Mateo"),
        member("lars", "Lars"),
    ];
    let first = asked(&server);
    assert_eq!(first.len(), 1, "opening it is one request");
    say(first[0], all, &server, &session, cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("field:Find a member"));
    (server, session, cx)
}

/// A pause as long as `delay-search`.
const PAUSE: Duration = Duration::from_millis(250);

#[gpui::test]
fn a_name_typed_is_one_request_and_the_members_stay_until_it_answers(cx: &mut TestAppContext) {
    let (server, session, cx) = open(cx);
    for letter in ["m", "a", "t", "e", "o"] {
        cx.simulate_input(letter);
        wait(Duration::from_millis(100), cx);
    }
    assert_eq!(asked(&server).len(), 1, "typing asks for nothing");
    wait(PAUSE, cx);
    let after = asked(&server);
    assert_eq!(after.len(), 2, "the pause asks, once");
    assert_eq!(query(&server, after[1]), "mateo");
    assert!(listed("Lars", cx), "the list stays:\n{}", outline(cx));
    say(
        after[1],
        vec![member("mateo", "Mateo")],
        &server,
        &session,
        cx,
    );
    assert!(
        listed("Mateo", cx) && !listed("Lars", cx),
        "{}",
        outline(cx)
    );

    // Enter asks at once, and the pause after it doesn't ask again.
    cx.simulate_keystrokes("backspace enter");
    cx.run_until_parked();
    assert_eq!(asked(&server).len(), 3);
    wait(PAUSE * 2, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(asked(&server).len(), 3, "the same words: nothing new");
}

#[gpui::test]
fn an_older_answer_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (server, session, cx) = open(cx);
    cx.simulate_input("l");
    wait(PAUSE, cx);
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("m");
    wait(PAUSE, cx);
    let after = asked(&server);
    let (older, newer) = (after[1], after[2]);
    assert_eq!(
        (query(&server, older), query(&server, newer)),
        ("l".into(), "m".into())
    );
    say(newer, vec![member("mateo", "Mateo")], &server, &session, cx);
    say(older, vec![member("lars", "Lars")], &server, &session, cx);
    assert!(
        listed("Mateo", cx) && !listed("Lars", cx),
        "{}",
        outline(cx)
    );

    // And the older one first: it isn't shown on the way.
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("a");
    wait(PAUSE, cx);
    cx.simulate_input("d");
    wait(PAUSE, cx);
    let after = asked(&server);
    let (older, newer) = (after[after.len() - 2], after[after.len() - 1]);
    say(older, vec![member("lars", "Lars")], &server, &session, cx);
    assert!(
        listed("Mateo", cx) && !listed("Lars", cx),
        "{}",
        outline(cx)
    );
    say(newer, vec![member("ada", "Ada")], &server, &session, cx);
    assert!(listed("Ada", cx), "{}", outline(cx));
}

#[gpui::test]
fn a_failed_search_says_so_and_asks_again_only_when_told(cx: &mut TestAppContext) {
    let (server, session, cx) = open(cx);
    cx.simulate_input("mat");
    wait(PAUSE, cx);
    let count = asked(&server).len();
    let error = ApiError::new(ErrorCode::Forbidden, "Not yours.");
    let last = *asked(&server).last().unwrap();
    server.say(Event::Reply(last, Err(BackendError::Api(error))));
    poke(&session, cx);
    wait(Duration::from_secs(5), cx);
    assert_eq!(asked(&server).len(), count, "no loop");
    support::admin::press("Try again", cx);
    assert_eq!(asked(&server).len(), count + 1);
}

/// Page `n` of 5,000 members, 100 to a page.
fn page_of(n: usize) -> Vec<Member> {
    (n * 100..(n + 1) * 100)
        .map(|i| member(&format!("p{i:04}"), &format!("Person {i:04}")))
        .collect()
}

#[gpui::test]
fn in_a_workspace_of_5000_a_page_comes_only_as_the_end_nears(cx: &mut TestAppContext) {
    let (server, session, cx) = open(cx);
    cx.simulate_input("p");
    wait(PAUSE, cx);
    let last = |server: &TestServer| *asked(server).last().unwrap();
    say_of(5_000, last(&server), page_of(0), &server, &session, cx);
    let shown = asked(&server).len();
    assert_eq!(shown, 2, "a page to open, one for the search, no more");
    cx.simulate_keystrokes("tab end");
    cx.run_until_parked();
    assert_eq!(asked(&server).len(), shown + 1, "the end nears: the next");
    say_of(5_000, last(&server), page_of(1), &server, &session, cx);
    assert_eq!(asked(&server).len(), shown + 1, "and not the ones after");

    // Past the 200 rows the model builds at a time, and back.
    for n in 2..4 {
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        assert_eq!(asked(&server).len(), shown + n);
        say_of(5_000, last(&server), page_of(n), &server, &session, cx);
    }
    assert!(!listed("Person 0001", cx) && listed("Person 0299", cx));
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    assert!(listed("Person 0001", cx), "{}", outline(cx));
    let shown = asked(&server).len() - 1;

    // The next one fails: the members stay, and only Try again asks.
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let error = ApiError::new(ErrorCode::Forbidden, "Not yours.");
    server.say(Event::Reply(last(&server), Err(BackendError::Api(error))));
    poke(&session, cx);
    cx.simulate_keystrokes("up end");
    wait(Duration::from_secs(5), cx);
    assert_eq!(asked(&server).len(), shown + 2, "no loop");
    support::admin::press("Try again", cx);
    assert_eq!(asked(&server).len(), shown + 3);
}
