//! The people tests' world: Ada, Mateo and the members of #general as the server answers
//! them, presence said, and the keys and clicks the tests drive (`tests/people.rs`,
//! `tests/people_panels.rs`).

#![allow(dead_code)] // each test binary uses its own part of this

use std::time::Duration;

use crate::support::world::id;
use crate::support::{TestServer, find, poke};
use gpui::{Entity, Modifiers, VisualTestContext, px, size};
use kizuna_client_core::backend::{
    CustomStatus, Member, MemberGroup, MemberPage, Presence, PresenceState,
};
use kizuna_desktop::shell::Shell;
use kizuna_feature_people::PeopleHost;
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, IdentityCommand, IdentityReply, PersonId,
    Profile, Push, Reply, Session,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::focus;

/// Ada, the signed-in person (`support::signed_in`).
pub fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

pub fn presence(person: PersonId, state: PresenceState) -> Presence {
    Presence {
        person,
        state,
        dnd_until_ms: None,
        invisible: false,
    }
}

/// The server says `person` is `state` now.
pub fn say_presence(
    server: &TestServer,
    session: &Entity<Session>,
    person: PersonId,
    state: PresenceState,
    cx: &mut VisualTestContext,
) {
    server.say(Event::Pushed(Push::PresenceChanged(presence(
        person, state,
    ))));
    poke(session, cx);
}

/// Mateo: a designer in Tokyo, in a meeting.
pub fn mateo() -> Profile {
    let mut p = Profile::new(id("mateo"), "mateo", "Mateo");
    p.title = "Designer".into();
    p.pronouns = "he/him".into();
    p.timezone = "Asia/Tokyo".into();
    p.status = Some(CustomStatus {
        emoji: "📅".into(),
        text: "In a meeting".into(),
        expires_at_ms: None,
    });
    p
}

pub fn member(name: &str, display: &str) -> Member {
    Member {
        person: id(name),
        username: name.into(),
        display_name: display.into(),
        nickname: String::new(),
        joined_at_ms: 1,
        roles: Vec::new(),
        role_until_ms: Some(Vec::new()),
        group: None,
        timed_out_until_ms: None,
        awaiting_rules: false,
        rules_agreed_at_ms: None,
    }
}

/// The server answers the last request `which` picks with `reply`.
pub fn answer(
    server: &TestServer,
    session: &Entity<Session>,
    which: impl Fn(&Command) -> bool,
    reply: Reply,
    cx: &mut VisualTestContext,
) {
    let asked = server.sent(which).expect("the request went");
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}

/// The server answers a request for profiles with Mateo's.
pub fn answer_profiles(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    answer(
        server,
        session,
        |c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })),
        Reply::Identity(IdentityReply::Profiles(vec![mateo()])),
        cx,
    );
}

/// The server answers the last member query (`roles`: one person's, else the list's).
pub fn answer_members(
    roles: bool,
    members: Vec<Member>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let total = u32::try_from(members.len()).unwrap();
    let page = MemberPage {
        members,
        total,
        groups: vec![MemberGroup { role: None, total }],
    };
    answer(
        server,
        session,
        |c| {
            matches!(c, Command::Directory(DirectoryCommand::FetchMembers(q))
                if q.people.is_empty() != roles)
        },
        Reply::Directory(DirectoryReply::Members(page)),
        cx,
    );
}

/// A wide window, so the right panel docks; its spring at rest.
pub fn wide(cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    settle(cx);
}

pub fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
}

pub fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

/// Whether a node with `role` has a name starting with `name`.
pub fn shows(tree: &Snapshot, role: &str, name: &str) -> bool {
    find(tree, role, |l| l.starts_with(name)).is_some()
}

/// Whether any node's name `matches`, whatever its role.
pub fn said(tree: &Snapshot, matches: impl Fn(&str) -> bool) -> bool {
    tree.root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref().is_some_and(&matches))
}

/// The people host: the popover and the status editor.
pub fn people(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Entity<PeopleHost> {
    cx.update(|_, cx| shell.read(cx).people().clone())
}

/// Clicks the control drawn with debug selector `name`.
pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}
