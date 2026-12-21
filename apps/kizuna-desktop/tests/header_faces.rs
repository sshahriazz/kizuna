//! The channel header's Members button and its faces (docs/04 §9.5, G54), headless: a Team's
//! channels show the count alone (their own members wait on G160), so no members page is
//! asked for; a Community's public channel asks for the workspace's first three, asks again
//! after a failure and when its member count changes.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::{BackendError, Refusal};
use kizuna_desktop::shell::Place;
use kizuna_session::{Command, DirectoryCommand, Event, Push, WorkspaceKind};
use support::world::{channel, id, shell, shell_window, workspace};
use support::{TestServer, poke};

/// The members pages of three the header asked for.
fn faces_asked(server: &TestServer) -> Vec<kizuna_session::CommandId> {
    server.all_sent(|c| {
        matches!(c, Command::Directory(DirectoryCommand::FetchMembers(q))
            if q.limit == 3 && q.people.is_empty())
    })
}

#[gpui::test]
fn a_teams_channel_shows_the_count_alone_and_asks_for_no_faces(cx: &mut TestAppContext) {
    let (_view, server, _session, cx) = shell_window(cx);
    cx.run_until_parked();
    assert!(faces_asked(&server).is_empty(), "a Team's #general");
}

#[gpui::test]
fn a_communitys_public_channel_asks_for_faces_again_after_a_failure_and_a_join(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    let mut acme = workspace("acme");
    acme.kind = WorkspaceKind::Community;
    server.say(Event::Pushed(Push::WorkspaceUpdated(acme)));
    poke(&session, cx);
    cx.run_until_parked();
    let asked = faces_asked(&server);
    assert_eq!(asked.len(), 1, "the workspace's first three");

    // It failed: not asked again in a loop, but at the header's next draw (another place,
    // then back).
    let refused = Err(BackendError::Refused(Refusal::NotConnected));
    server.say(Event::Reply(asked[0], refused));
    poke(&session, cx);
    cx.run_until_parked();
    assert_eq!(faces_asked(&server).len(), 1, "no loop");
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |n, cx| n.open(Place::Inbox, cx));
    cx.run_until_parked();
    nav.update(cx, |n, cx| n.open(Place::Channel(id("general")), cx));
    cx.run_until_parked();
    assert_eq!(faces_asked(&server).len(), 2, "asked again");

    // Someone joined: the count moved, so the faces are asked for again.
    let mut general = channel("acme", "general", 0);
    general.member_count += 1;
    server.say(Event::Pushed(Push::ChannelCreated(general)));
    poke(&session, cx);
    cx.run_until_parked();
    assert_eq!(faces_asked(&server).len(), 3, "asked after the join");
}
