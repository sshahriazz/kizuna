//! The DM tests' world: Ada's DMs, read states and presence as the server answers them, the
//! window opened on them, and the keys and searches the tests drive (`tests/dms.rs`,
//! `tests/dm_details.rs`, `tests/channel_pins.rs`).

#![allow(dead_code)] // each test binary uses its own part of this

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    Dm, DmPage, LastMessage, PersonFound, Presence, PresenceState, ReadState, ReadStateCommand,
    ReadStateReply,
};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::{Place, Shell};
use kizuna_session::{
    Command, ConversationCommand, ConversationReply, Event, IdentityCommand, IdentityReply,
    PersonId, Profile, Reply, Session,
};
use kizuna_ui_kit::focus;

use crate::support::world::{id, shell_window};
use crate::support::{NOW_MS, TestServer, poke};

pub(crate) const MINUTE: i64 = 60_000;

/// Ada, the signed-in person (`support::signed_in`).
pub(crate) fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

pub(crate) fn profiles() -> Vec<Profile> {
    ["aiko", "mateo", "lars", "mei", "priya", "noor"]
        .into_iter()
        .map(|handle| {
            let mut name = handle.to_owned();
            name[..1].make_ascii_uppercase();
            Profile::new(id(handle), handle, name)
        })
        .chain([Profile::new(ada(), "ada", "Ada")])
        .collect()
}

/// A DM (or a group, with more than one person) on channel `channel`, active `ago` minutes
/// ago; `said`: its newest message's seq, author and words.
pub(crate) fn dm(
    channel: &str,
    with: &[&str],
    ago: i64,
    said: Option<(u64, PersonId, &str)>,
) -> Dm {
    let activity_ms = NOW_MS - ago * MINUTE;
    Dm {
        channel: id(channel),
        participants: with.iter().map(|p| id(p)).collect(),
        created_by: None,
        created_at_ms: 1,
        last_seq: said.map_or(0, |(seq, _, _)| seq),
        last_message: said.map(|(seq, author, text)| LastMessage {
            id: id(&format!("{channel}{seq}")),
            author,
            text: text.into(),
            created_at_ms: activity_ms,
            unreadable: false,
        }),
        activity_ms,
        group: with.len() > 1,
        name: String::new(),
    }
}

/// Aiko (online, three messages, two unread), Mateo (away; you said last), the group with Mei
/// and Priya (read), Lars (offline, nothing said yet).
pub(crate) fn dms() -> Vec<Dm> {
    vec![
        dm(
            "with-aiko",
            &["aiko"],
            5,
            Some((3, id("aiko"), "Still on for Friday?")),
        ),
        dm(
            "with-mateo",
            &["mateo"],
            30,
            Some((2, ada(), "See you there")),
        ),
        dm(
            "plans",
            &["mei", "priya"],
            60,
            Some((5, id("mei"), "Booked the table")),
        ),
        dm("with-lars", &["lars"], 600, None),
    ]
}

pub(crate) fn read(channel: &str, seq: u64, mentions: u32) -> ReadState {
    ReadState {
        channel: id(channel),
        workspace: None,
        last_read_seq: seq,
        last_read_message: None,
        mention_count: mentions,
        last_mention_seq: 0,
    }
}

pub(crate) fn presence(who: &str, state: PresenceState) -> Presence {
    Presence {
        person: id(who),
        state,
        dnd_until_ms: None,
        invisible: false,
    }
}

/// The server answers the last command `which` picks with `reply`, if one was sent.
pub(crate) fn answer(
    server: &TestServer,
    session: &Entity<Session>,
    which: impl Fn(&Command) -> bool,
    reply: Reply,
    cx: &mut VisualTestContext,
) -> bool {
    let Some(asked) = server.sent(which) else {
        return false;
    };
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
    true
}

/// The server answers the DM list, who is in it, their presence and the read states.
pub(crate) fn answer_dms(
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let page = DmPage {
        dms: dms(),
        more: false,
    };
    let fetched = answer(
        server,
        session,
        |c| matches!(c, Command::Conversation(ConversationCommand::FetchDms(_))),
        Reply::Conversation(ConversationReply::Dms(page)),
        cx,
    );
    assert!(fetched, "the sidebar asked for the DM list");
    answer(
        server,
        session,
        |c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })),
        Reply::Identity(IdentityReply::Profiles(profiles())),
        cx,
    );
    let watched = answer(
        server,
        session,
        |c| matches!(c, Command::Identity(IdentityCommand::SubscribePresence { people }) if people.contains(&id("aiko"))),
        Reply::Identity(IdentityReply::Presences(vec![
            presence("aiko", PresenceState::Online),
            presence("mateo", PresenceState::Idle),
        ])),
        cx,
    );
    assert!(watched, "the DMs' people are watched");
    let states = vec![
        read("with-aiko", 1, 2),
        read("with-mateo", 2, 0),
        read("plans", 5, 0),
    ];
    let reads = answer(
        server,
        session,
        |c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::FetchReadStates { .. })
            )
        },
        Reply::ReadState(ReadStateReply::ReadStates(states)),
        cx,
    );
    assert!(reads, "the read states were asked for");
}

/// A signed-in window, wide, with the DMs in.
pub(crate) fn dm_window(
    cx: &mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    answer_dms(&server, &session, cx);
    (view, server, session, cx)
}

pub(crate) fn place(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Place> {
    shell.read_with(cx, |s, cx| s.nav().read(cx).place())
}

pub(crate) fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

/// Types `text` into the focused field.
pub(crate) fn type_in(text: &str, cx: &mut VisualTestContext) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

/// The typing pauses (`delay-search`), and the server finds `people` for the last people search.
pub(crate) fn found(
    server: &TestServer,
    session: &Entity<Session>,
    people: &[&str],
    cx: &mut VisualTestContext,
) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    // In the order asked: the server's best match first.
    let found = people
        .iter()
        .filter_map(|handle| profiles().into_iter().find(|p| p.username == *handle))
        .map(|profile| PersonFound {
            profile,
            member: false,
            invited: false,
        })
        .collect();
    let answered = answer(
        server,
        session,
        |c| matches!(c, Command::Identity(IdentityCommand::SearchPeople { .. })),
        Reply::Identity(IdentityReply::People(found)),
        cx,
    );
    assert!(answered, "the picker searched for people");
}
