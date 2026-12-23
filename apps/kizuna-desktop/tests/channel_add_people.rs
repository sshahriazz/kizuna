//! Adding people to a private channel (G66) and making one with its first people, headless:
//! a name typed is one search; each person chosen is one request, sent once however often Add
//! is pressed; those the server refuses stay chosen with why, those it took go; all in, the
//! dialog closes, says who was added and the details are read again. An announcement channel
//! (G152) is made from the same dialog, and people added to one only read it.

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::access::AccessLevel;
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, ChannelAccessChange, ChannelDetails, MemberPage, PersonFound,
    Subject,
};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_feature_channels::ShowDetails;
use kizuna_session::{
    ApiError, BackendError, ChannelKind, Command, CommandId, ConversationCommand,
    ConversationReply, DirectoryCommand, DirectoryReply, ErrorCode, Event, IdentityCommand,
    IdentityReply, PersonId, Profile, Reply, Session,
};
use people_world::member;
use support::steps::{answer, down_to, me, outline, outline_of, tab_to};
use support::world::{channel, id, shell, shell_window};
use support::{TestServer, activate, baseline, find, poke, snapshot, wait};

fn profile(handle: &str) -> Profile {
    let mut name = handle.to_owned();
    name[..1].make_ascii_uppercase();
    Profile::new(id(handle), handle, name)
}

/// A search for people: of the workspace's members, or (a wrong one here) of the whole server.
const fn searches(c: &Command) -> bool {
    matches!(
        c,
        Command::Directory(DirectoryCommand::FetchMembers(_))
            | Command::Identity(IdentityCommand::SearchPeople { .. })
    )
}

/// The server answers the last search as it does: the workspace's members' with `members`; the
/// whole server's with `outsiders` too, first, cut at 20.
fn found(
    members: &[&str],
    outsiders: &[&str],
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let asked = server.sent(searches).expect("a search went");
    let reply = match server.command(asked) {
        Some(Command::Directory(DirectoryCommand::FetchMembers(q))) => {
            assert_eq!(q.workspace, id("acme"));
            Reply::Directory(DirectoryReply::Members(MemberPage {
                members: members
                    .iter()
                    .map(|m| member(m, &profile(m).name()))
                    .collect(),
                total: u32::try_from(members.len()).unwrap(),
                groups: Vec::new(),
            }))
        }
        _ => {
            let outside = outsiders.iter().map(|p| (p, false));
            let everyone = outside.chain(members.iter().map(|p| (p, true)));
            let people = everyone.take(20).map(|(handle, member)| PersonFound {
                profile: profile(handle),
                member,
                invited: false,
            });
            Reply::Identity(IdentityReply::People(people.collect()))
        }
    };
    answer(server, session, searches, reply, cx);
}

const fn adds(c: &Command) -> bool {
    matches!(c, Command::Access(AccessCommand::AddToChannel { .. }))
}

const fn asks_details(c: &Command) -> bool {
    matches!(
        c,
        Command::Conversation(ConversationCommand::FetchChannelDetails { .. })
    )
}

/// The request that adds `person`.
fn adding(server: &TestServer, person: PersonId) -> Option<(CommandId, AccessLevel)> {
    let asked = server.sent(|c| {
        matches!(c, Command::Access(AccessCommand::AddToChannel { person: p, .. }) if *p == person)
    })?;
    match server.command(asked)? {
        Command::Access(AccessCommand::AddToChannel { level, .. }) => Some((asked, level)),
        _ => None,
    }
}

/// `query` typed, searched once, and the first of `people` chosen.
fn choose(
    query: &str,
    people: &[&str],
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let before = server.all_sent(searches).len();
    cx.simulate_input(query);
    cx.run_until_parked();
    assert_eq!(
        server.all_sent(searches).len(),
        before,
        "it waits for a pause"
    );
    wait(Duration::from_millis(300), cx);
    assert_eq!(server.all_sent(searches).len(), before + 1, "one search");
    found(people, &[], server, session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// Private #design (`kind`), managed by Ada with Aiko in it, its details open.
fn private_details(
    kind: ChannelKind,
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let shell = shell(&view, cx);
    shell.update(cx, |s, cx| {
        s.nav()
            .update(cx, |n, cx| n.open(Place::Channel(id("design")), cx));
    });
    cx.dispatch_action(ShowDetails);
    wait(Duration::from_secs(2), cx);
    answer(
        &server,
        &session,
        asks_details,
        details(kind, &["aiko"]),
        cx,
    );
    (view, server, session, cx)
}

fn details(kind: ChannelKind, members: &[&str]) -> Reply {
    let mut found = channel("acme", "design", 1);
    found.kind = kind;
    found.is_private = true;
    found.created_by = Some(me());
    let mut people = vec![me()];
    people.extend(members.iter().map(|m| id(m)));
    Reply::Conversation(ConversationReply::Details(Box::new(ChannelDetails {
        channel: found,
        created_by_name: "Ada".into(),
        can_manage: true,
        everyone: false,
        members: people,
        next_post_at_ms: None,
    })))
}

/// Tab until the button named exactly `name` has focus (another of its name may be under the
/// dialog: the composer's Add).
fn tab_onto(name: &str, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        let tree = snapshot(cx);
        let here = tree
            .root
            .walk()
            .into_iter()
            .any(|(_, n)| n.focused && n.role == "Button" && n.label.as_deref() == Some(name));
        if here {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!("{name} never took focus:\n{}", outline(cx));
}

fn added(person: PersonId, level: AccessLevel) -> Reply {
    Reply::Access(AccessReply::ChannelAccessChanged(ChannelAccessChange {
        workspace: id("acme"),
        channel: id("design"),
        who: Subject::Person(person),
        level: Some(level),
        member_count: 3,
        until_ms: None,
        is_private: true,
    }))
}

fn said(session: &Entity<Session>, cx: &mut VisualTestContext) -> Option<String> {
    session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()))
}

#[gpui::test]
fn people_are_added_once_each_and_the_refused_stay_with_why(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = private_details(ChannelKind::Text, cx);
    tab_to("Button", |l| l == "Add people", cx);
    activate(cx, "enter");
    // Aiko is in it already: not offered.
    choose("me", &["mei", "aiko", "mateo"], &server, &session, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Remove Mei").is_some(),
        "{}",
        outline(cx)
    );
    choose("mateo", &["aiko", "mateo"], &server, &session, cx);
    let tree = snapshot(cx);
    assert!(find(&tree, "Button", |l| l == "Remove Aiko").is_none());
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check(
        "channels-add-people",
        &outline_of("Dialog", "Add people", cx),
    );

    // Enter in the empty field adds; pressed again and again, still once each.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter enter");
    cx.run_until_parked();
    assert_eq!(server.all_sent(adds).len(), 2, "one request for each");
    let (mei, level) = adding(&server, id("mei")).unwrap();
    assert_eq!(level, AccessLevel::Post);
    let (mateo, _) = adding(&server, id("mateo")).unwrap();
    server.say(Event::Reply(mei, Ok(added(id("mei"), level))));
    let error = ApiError::new(ErrorCode::NotFound, "That person has left the workspace.");
    server.say(Event::Reply(mateo, Err(BackendError::Api(error))));
    let before = server.all_sent(asks_details).len();
    poke(&session, cx);
    let all = outline(cx);
    assert!(
        find(&snapshot(cx), "Dialog", |l| l == "Add people").is_some(),
        "it stays for Mateo:\n{all}"
    );
    assert!(
        all.contains("Mateo: That person has left the workspace."),
        "{all}"
    );
    assert!(!all.contains("Remove Mei"), "Mei is in:\n{all}");
    assert_eq!(said(&session, cx).as_deref(), Some("Added Mei."));
    assert_eq!(
        server.all_sent(asks_details).len(),
        before + 1,
        "read again, once"
    );

    // Again: only Mateo is asked for; in, the dialog closes and focus goes back.
    tab_onto("Add", cx);
    activate(cx, "enter");
    assert_eq!(server.all_sent(adds).len(), 3, "not Mei a second time");
    let (again, level) = adding(&server, id("mateo")).unwrap();
    server.say(Event::Reply(again, Ok(added(id("mateo"), level))));
    poke(&session, cx);
    let tree = snapshot(cx);
    assert!(find(&tree, "Dialog", |_| true).is_none(), "{}", outline(cx));
    assert!(
        find(&tree, "Button", |l| l == "Add people").is_some_and(|n| n.focused),
        "{}",
        outline(cx)
    );
}

#[gpui::test]
fn nobody_chosen_is_said_and_a_dropped_connection_never_asks_twice(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = private_details(ChannelKind::Text, cx);
    tab_to("Button", |l| l == "Add people", cx);
    activate(cx, "enter");
    // Add with nobody chosen asks for nothing.
    tab_onto("Add", cx);
    activate(cx, "enter");
    assert!(server.all_sent(adds).is_empty());
    assert!(
        outline(cx).contains("Choose someone first."),
        "{}",
        outline(cx)
    );
    tab_to("TextInput", |l| l.starts_with("People"), cx);
    choose("mei", &["mei"], &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let (mei, _) = adding(&server, id("mei")).unwrap();
    // The connection drops meanwhile, and the answer comes on the next: not asked twice.
    server.say(Event::Status(kizuna_session::Status::Offline));
    poke(&session, cx);
    server.say(Event::Status(support::world::connected(10)));
    let error = ApiError::new(ErrorCode::Forbidden, "You can't add people here.");
    server.say(Event::Reply(mei, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert!(
        outline(cx).contains("Mei: You can't add people here."),
        "{}",
        outline(cx)
    );
    assert_eq!(server.all_sent(adds).len(), 1);
}

#[gpui::test]
fn people_added_to_an_announcement_channel_only_read_it(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = private_details(ChannelKind::Announcement, cx);
    tab_to("Button", |l| l == "Add people", cx);
    activate(cx, "enter");
    choose("mei", &["mei"], &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(adding(&server, id("mei")).unwrap().1, AccessLevel::See);
}

#[gpui::test]
fn closed_while_adding_it_still_says_how_it_ended(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = private_details(ChannelKind::Text, cx);
    tab_to("Button", |l| l == "Add people", cx);
    activate(cx, "enter");
    choose("mei", &["mei"], &server, &session, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let (mei, _) = adding(&server, id("mei")).unwrap();
    cx.simulate_keystrokes("escape");
    wait(Duration::from_secs(1), cx);
    assert!(find(&snapshot(cx), "Dialog", |_| true).is_none());
    let error = ApiError::new(ErrorCode::Forbidden, "You can't add people here.");
    server.say(Event::Reply(mei, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Mei: You can't add people here.")
    );
}

#[gpui::test]
fn opened_again_while_adding_it_still_says_how_the_first_ended(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = private_details(ChannelKind::Text, cx);
    for name in ["mei", "mateo"] {
        tab_to("Button", |l| l == "Add people", cx);
        activate(cx, "enter");
        choose(name, &[name], &server, &session, cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        wait(Duration::from_secs(1), cx);
    }
    tab_to("Button", |l| l == "Add people", cx);
    activate(cx, "enter");
    let (mei, level) = adding(&server, id("mei")).unwrap();
    let (mateo, _) = adding(&server, id("mateo")).unwrap();
    server.say(Event::Reply(mei, Ok(added(id("mei"), level))));
    poke(&session, cx);
    assert_eq!(said(&session, cx).as_deref(), Some("Added Mei."));
    let error = ApiError::new(ErrorCode::Forbidden, "You can't add people here.");
    server.say(Event::Reply(mateo, Err(BackendError::Api(error))));
    poke(&session, cx);
    assert_eq!(
        said(&session, cx).as_deref(),
        Some("Mateo: You can't add people here.")
    );
    // The dialog open now is its own: still there, usable, and it knows Mei is in.
    cx.simulate_input("m");
    cx.simulate_input("e");
    wait(Duration::from_millis(300), cx);
    found(&["mei", "meiko"], &[], &server, &session, cx);
    let dialog = outline_of("Dialog", "Add people", cx);
    assert!(
        dialog.contains("Meiko") && !dialog.contains("\"Mei\""),
        "{dialog}"
    );
}

/// The Create a channel dialog, with a name typed.
fn creating(name: &str, cx: &mut VisualTestContext) {
    tab_to("Button", |l| l == "acme: workspace menu", cx);
    activate(cx, "enter");
    down_to("Create channel", cx);
    activate(cx, "enter");
    cx.simulate_input(name);
}

#[gpui::test]
fn a_private_channel_is_made_with_its_first_people(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    creating("plans", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "TextInput", |l| l.starts_with("People")).is_none(),
        "a public channel needs nobody added:\n{}",
        outline(cx)
    );
    tab_to("Switch", |l| l.starts_with("Private"), cx);
    activate(cx, "space");
    tab_to("TextInput", |l| l.starts_with("People"), cx);
    choose("mei", &["mei"], &server, &session, cx);
    choose("mateo", &["mateo"], &server, &session, cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check(
        "channels-create-private",
        &outline_of("Dialog", "Create a channel", cx),
    );
    tab_to("Button", |l| l == "Create", cx);
    activate(cx, "enter");
    let made = server.sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::CreateChannel { private: true, members, .. })
                if *members == [id("mei"), id("mateo")]
        )
    });
    assert!(made.is_some(), "{}", outline(cx));
}

#[gpui::test]
fn an_announcement_channel_is_made_and_opens(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    creating("news", cx);
    tab_to("RadioButton", |l| l == "Text", cx);
    for _ in 0..3 {
        if find(&snapshot(cx), "RadioButton", |l| l == "Announcement")
            .unwrap()
            .focused
        {
            break;
        }
        activate(cx, "right");
    }
    assert!(
        outline(cx).contains("Only admins and moderators post"),
        "{}",
        outline(cx)
    );
    // Private, moderators don't post in it either (they may not even see it).
    tab_to("Switch", |l| l.starts_with("Private"), cx);
    activate(cx, "space");
    let all = outline(cx);
    assert!(
        all.contains("Only you and admins post") && !all.contains("moderators post"),
        "{all}"
    );
    activate(cx, "space");
    assert!(outline(cx).contains("Only admins and moderators post"));
    tab_to("Button", |l| l == "Create", cx);
    activate(cx, "enter");
    let made = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::CreateChannel { name, kind, .. })
                    if name == "news" && *kind == ChannelKind::Announcement
            )
        })
        .expect("an announcement channel was asked for");
    let mut news = channel("acme", "news", 2);
    news.kind = ChannelKind::Announcement;
    let reply = Reply::Conversation(ConversationReply::ChannelCreated(news));
    server.say(Event::Reply(made, Ok(reply)));
    poke(&session, cx);
    let place = shell(&view, cx).read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::Channel(id("news"))));
}

/// Someone who isn't in the workspace is never offered, and however many of the server's
/// people have the name, its own member is found (Add people, and a new channel's first ones).
#[gpui::test]
fn only_the_workspace_s_members_are_offered(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = private_details(ChannelKind::Text, cx);
    let outsiders: Vec<String> = (0..20).map(|n| format!("meg{n}")).collect();
    let outsiders: Vec<&str> = outsiders.iter().map(String::as_str).collect();
    let offers = |server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext| {
        cx.simulate_input("me");
        wait(Duration::from_millis(300), cx);
        found(&["mei"], &outsiders, server, session, cx);
        let all = outline(cx);
        assert!(!all.contains("Meg0"), "not in the workspace:\n{all}");
        assert!(all.contains("Mei"), "hidden by those who aren't:\n{all}");
    };
    tab_to("Button", |l| l == "Add people", cx);
    activate(cx, "enter");
    offers(&server, &session, cx);
    // Once clears the field, once more closes.
    cx.simulate_keystrokes("escape escape");
    wait(Duration::from_secs(1), cx);
    creating("plans", cx);
    tab_to("Switch", |l| l.starts_with("Private"), cx);
    activate(cx, "space");
    tab_to("TextInput", |l| l.starts_with("People"), cx);
    offers(&server, &session, cx);
}
