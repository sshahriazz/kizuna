//! People panels, live (S11), headless: a profile opened over another watches its own
//! person's presence; the member the keyboard is on stays theirs as the list reorders.

#![allow(clippy::unwrap_used)]

mod people_world;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::PresenceState;
use kizuna_feature_people::{PeopleEvent, ToggleMembers};
use kizuna_session::{Command, IdentityCommand, IdentityReply, Reply};
use people_world::{
    answer, answer_members, focused, member, people, said, say_presence, settle, wide,
};
use support::world::{id, shell, shell_window};
use support::{activate, snapshot};

#[gpui::test]
fn a_profile_opened_over_another_watches_its_persons_presence(cx: &mut TestAppContext) {
    let (view, _server, session, cx) = shell_window(cx);
    wide(cx);
    let shell = shell(&view, cx);
    let people = people(&shell, cx);
    for person in ["mateo", "aiko"] {
        cx.update(|window, cx| {
            people.update(cx, |p, cx| {
                let event = PeopleEvent::FullProfile {
                    person: id(person),
                    workspace: Some(id("acme")),
                };
                p.ask(event, window, cx);
            });
        });
        settle(cx);
    }
    let watched = session.read_with(cx, |s, _| s.engine().presences().subscribed());
    assert!(
        watched.contains(&id("aiko")),
        "the second profile's person is watched: {watched:?}"
    );
    assert!(!watched.contains(&id("mateo")), "the first one's no longer");
}

#[gpui::test]
fn the_keyboards_member_stays_theirs_as_the_list_reorders(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    wide(cx);
    let shell = shell(&view, cx);
    cx.dispatch_action(ToggleMembers);
    settle(cx);
    let members = vec![
        member("ada", "Ada"),
        member("mateo", "Mateo"),
        member("lars", "Lars"),
    ];
    answer_members(false, members, &server, &session, cx);
    let order = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            let panel = s.members_panel().expect("the member list");
            panel
                .read(cx)
                .model()
                .rows
                .as_slice()
                .iter()
                .filter_map(|r| match r {
                    kizuna_client_view::people::MemberRow::Member(m) => Some(m.name.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    let before = order(cx);
    let (first, last) = (before[0].clone(), before[before.len() - 1].clone());
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("list:Members"));

    // The last one comes online and moves up: the keyboard stays on the first.
    say_presence(
        &server,
        &session,
        id(&last.to_lowercase()),
        PresenceState::Online,
        cx,
    );
    let after = order(cx);
    assert_eq!(after[0], last, "online first: {after:?}");
    activate(cx, "enter");
    let profiles = ["ada", "mateo", "lars"]
        .into_iter()
        .map(|h| {
            let mut name = h.to_owned();
            name[..1].make_ascii_uppercase();
            kizuna_session::Profile::new(id(h), h, name)
        })
        .collect();
    answer(
        &server,
        &session,
        |c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })),
        Reply::Identity(IdentityReply::Profiles(profiles)),
        cx,
    );
    let tree = snapshot(cx);
    assert!(
        said(&tree, |l| l.starts_with(&format!("{first}'s profile"))),
        "Enter opened {first}'s profile:\n{}",
        tree.root.outline()
    );
}
