//! Onboarding's last steps, headless (S19): a live session on a [`TestServer`] whose HTTP calls
//! go to a test's [`Api`], signed in as a new account (or as Ada), the window on it, and ways
//! to see and move through what onboarding shows.

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::sign_in::Principal;
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::onboarding::{Onboarding, Step};
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, Reply, Session, StoredSession,
    WorkspacePolicy,
};

use super::api::Api;
use super::world::connected;
use super::{TestServer, find, kit, poke, snapshot, stage, window};

/// Ada, the test person.
pub const ADA: &str = "00000000-0000-7000-8000-000000000001";

/// Everyone may create workspaces (owner decision).
pub const EVERYONE: WorkspacePolicy = WorkspacePolicy {
    admins_only: false,
    may_create: true,
};

/// A live session on a test server, HTTP calls to `api`, signed in as Ada (`confirmed`: her
/// username chosen; else a new account, "ada" proposed).
pub fn session_at(
    api: &Api,
    confirmed: bool,
    cx: &mut TestAppContext,
) -> (Entity<Session>, TestServer) {
    kit(cx);
    let server = TestServer::default();
    let backend = Box::new(server.clone());
    let session = cx.update(|cx| kizuna_session::init_as_server_at(backend, &api.base, cx));
    if !confirmed {
        let account = StoredSession {
            token: "test".into(),
            session_id: "test-session".into(),
            device_id: "test-device".into(),
            principal: Principal {
                id: ADA.into(),
                username: "ada".into(),
                username_confirmed: false,
                display_name: "Ada".into(),
            },
        };
        cx.update(|cx| session.update(cx, |s, cx| s.sign_in_as(account, cx)))
            .unwrap();
    }
    (session, server)
}

/// The window on `session`, connected: past the launch.
pub fn connected_window<'a>(
    session: &Entity<Session>,
    server: &TestServer,
    cx: &'a mut TestAppContext,
) -> (Entity<AppView>, &'a mut VisualTestContext) {
    let (view, cx) = window(session, cx);
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    poke(session, cx);
    (view, cx)
}

/// The window on `session` at launch, its workspaces coming back empty while it waits for
/// them: onboarding's first run opens.
pub fn launch_empty<'a>(
    session: &Entity<Session>,
    server: &TestServer,
    cx: &'a mut TestAppContext,
) -> (Entity<AppView>, &'a mut VisualTestContext) {
    let (view, cx) = window(session, cx);
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    server.say(Event::Welcome(kizuna_session::ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: std::time::Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(kizuna_session::PersonId::parse(ADA).unwrap()),
        start: kizuna_client_core::backend::SessionStart::New,
        presence_kept: false,
    }));
    poke(session, cx);
    assert_eq!(stage(&view, cx), "launch", "waiting for the workspaces");
    answer_workspaces(server, session, Vec::new(), cx);
    assert_eq!(step(&view, cx), Step::FirstRun);
    (view, cx)
}

/// The server answers the person's workspaces (and the policy, everyone) with `workspaces`,
/// asking for them first if nobody has.
pub fn answer_workspaces(
    server: &TestServer,
    session: &Entity<Session>,
    workspaces: Vec<kizuna_session::Workspace>,
    cx: &mut VisualTestContext,
) {
    let fetch = |c: &Command| matches!(c, Command::Directory(DirectoryCommand::FetchMyWorkspaces));
    if server.sent(fetch).is_none() {
        session.update(cx, |s, cx| s.refresh_workspaces(cx));
        cx.run_until_parked();
    }
    let asked = server.sent(fetch).expect("the workspaces were asked for");
    let mine = DirectoryReply::MyWorkspaces {
        workspaces,
        policy: EVERYONE,
    };
    server.say(Event::Reply(asked, Ok(Reply::Directory(mine))));
    poke(session, cx);
}

/// Onboarding, while it shows.
pub fn onboarding(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<Onboarding> {
    view.read_with(cx, |v, _| match v.stage() {
        Stage::Onboarding(o) => o.clone(),
        _ => panic!("not onboarding"),
    })
}

/// Onboarding's step showing.
pub fn step(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Step {
    assert_eq!(stage(view, cx), "onboarding");
    onboarding(view, cx).read_with(cx, |o, _| o.step())
}

/// Tab until the node with `role` named `name` has focus.
pub fn tab_to(role: &str, name: &str, cx: &mut VisualTestContext) {
    for _ in 0..40 {
        let tree = snapshot(cx);
        if find(&tree, role, |l| l == name).is_some_and(|n| n.focused) {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!(
        "{role} {name:?} never took focus:\n{}",
        snapshot(cx).root.outline()
    );
}

/// Whether the node with `role` named `name` has focus.
pub fn focused(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), role, |l| l == name).is_some_and(|n| n.focused)
}

/// The window's tree outlined, for a baseline.
pub fn outline(cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    tree.root.outline()
}
