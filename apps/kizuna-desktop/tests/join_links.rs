//! Joining by invite from the main view, headless: "Create a workspace" previews an invite
//! before joining (G79: S19's join screen, its card and Accept invite), and the workspace
//! joined opens with focus on its head (G134). Invite links handed to the app (G78): one for
//! this server opens that preview in the main view; one for another server says whose it is;
//! one handed while the app launches waits for the main view; one handed while a join is on its
//! way waits for its answer (opened if it failed, said if it joined); an open dialog closes
//! first; signed out, onboarding's join step takes it, as it does while a new account waits
//! for its workspaces. The HTTP side (the preview) is an `Api`
//! on a loopback port.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{ApiError, ErrorCode};
use kizuna_client_view::onboarding::JoinPhase;
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::main_view::MainEvent;
use kizuna_desktop::onboarding::Step;
use kizuna_desktop::shell::{Place, Shell};
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Event, Reply, Session};
use support::api::{self, Api};
use support::arrival::{answer_workspaces, connected_window, onboarding, session_at, step};
use support::world::{id, shell, workspace};
use support::{NOW_MS, TestServer, activate, baseline, find, poke, snapshot, stage, window};

const CODE: &str = "8XK2PQ7M4D9R";
const DAY_MS: i64 = 86_400_000;

/// An API whose one invite is [`CODE`], to Tea Circle.
fn previews() -> Api {
    Api::start(|method, path, _| match (method, path) {
        ("GET", p) if p == format!("/v1/invites/{CODE}") => api::preview(CODE, NOW_MS + 6 * DAY_MS),
        _ => (404, "{}".to_owned()),
    })
}

/// The app's link to [`CODE`] on the server at `api`.
fn link(api: &Api) -> String {
    let host = api.base.trim_start_matches("http://");
    format!("kizuna://{host}/invite/8XK2-PQ7M-4D9R")
}

/// Ada's main view on "acme", the HTTP side at `api`.
fn main_view<'a>(
    api: &Api,
    cx: &'a mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &'a mut VisualTestContext,
) {
    let (session, server) = session_at(api, true, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    answer_workspaces(&server, &session, vec![workspace("acme")], cx);
    assert_eq!(stage(&view, cx), "main");
    (view, server, session, cx)
}

fn open_urls(view: &Entity<AppView>, urls: &[String], cx: &mut VisualTestContext) {
    view.update_in(cx, |app, window, cx| app.open_urls(urls, window, cx));
    cx.run_until_parked();
}

fn place(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Place> {
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.read_with(cx, |n, _| n.place())
}

fn focused(role: &str, name: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), role, |l| l == name).is_some_and(|n| n.focused)
}

/// The server answers the join of [`CODE`] with "tea".
fn joined(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let accept = |c: &Command| match c {
        Command::Directory(DirectoryCommand::AcceptInvite { code }) => code == CODE,
        _ => false,
    };
    let asked = server.sent(accept).expect("the join went");
    let tea = Reply::Directory(DirectoryReply::Joined(workspace("tea")));
    server.say(Event::Reply(asked, Ok(tea)));
    poke(session, cx);
}

/// The invite's card shows, keys on Accept invite.
fn previewed(cx: &mut VisualTestContext) {
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Group", |l| l == "Invite to Tea Circle").is_some(),
        "{}",
        tree.root.outline()
    );
    assert!(
        focused("Button", "Accept invite", cx),
        "{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn create_a_workspace_previews_an_invite_then_joins(cx: &mut TestAppContext) {
    let api = previews();
    let (view, server, session, cx) = main_view(&api, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::NewWorkspace, cx));
    cx.run_until_parked();
    support::arrival::tab_to("TextInput", "Invite link or code", cx);
    cx.simulate_input("8XK2");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let join = |c: &Command| matches!(c, Command::Directory(DirectoryCommand::AcceptInvite { .. }));
    assert!(server.sent(join).is_none(), "unfinished: nothing sent");
    cx.simulate_input("-PQ7M-4D9R");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(server.sent(join).is_none(), "a preview first (G79)");
    previewed(cx);
    let tree = snapshot(cx);
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    let main = find(&tree, "Main", |_| true).unwrap().outline();
    baseline::check("workspaces-join-preview", &main);

    activate(cx, "enter");
    joined(&server, &session, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
    assert!(
        focused("Button", "tea: workspace menu", cx),
        "focus on the head (G134):\n{}",
        snapshot(cx).root.outline()
    );
}

#[gpui::test]
fn an_invite_link_opens_its_preview_in_the_main_view(cx: &mut TestAppContext) {
    let api = previews();
    let (view, server, session, cx) = main_view(&api, cx);
    open_urls(&view, &[link(&api)], cx);
    let shell = shell(&view, cx);
    assert_eq!(place(&shell, cx), Some(Place::NewWorkspace));
    previewed(cx);
    activate(cx, "enter");
    joined(&server, &session, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
}

#[gpui::test]
fn the_https_link_works_too_and_other_links_do_nothing(cx: &mut TestAppContext) {
    let api = previews();
    let (view, _server, _session, cx) = main_view(&api, cx);
    let shell = shell(&view, cx);
    let before = place(&shell, cx);
    open_urls(&view, &["kizuna://settings".to_owned()], cx);
    assert_eq!(place(&shell, cx), before, "not an invite: nothing moves");
    let https = format!("{}/invite/8xk2-pq7m-4d9r", api.base);
    open_urls(&view, &[https], cx);
    assert_eq!(place(&shell, cx), Some(Place::NewWorkspace));
    previewed(cx);
}

#[gpui::test]
fn a_link_for_another_server_says_whose_it_is(cx: &mut TestAppContext) {
    let api = previews();
    let (view, _server, session, cx) = main_view(&api, cx);
    open_urls(
        &view,
        &["kizuna://chat.other.org/invite/ABCD-EFGH-JKMN".to_owned()],
        cx,
    );
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    let said = said.unwrap_or_default();
    assert!(said.contains("chat.other.org"), "{said}");
    let tree = snapshot(cx);
    let shown = tree.root.walk().into_iter().any(|(_, n)| {
        n.label
            .as_deref()
            .is_some_and(|l| l.contains("chat.other.org"))
    });
    assert!(shown, "said under the field too:\n{}", tree.root.outline());
}

#[gpui::test]
fn a_link_handed_while_launching_waits_for_the_main_view(cx: &mut TestAppContext) {
    let api = previews();
    let (session, server) = session_at(&api, true, cx);
    let (view, cx) = window(&session, cx);
    assert_eq!(stage(&view, cx), "launch");
    open_urls(&view, &[link(&api)], cx);
    assert_eq!(stage(&view, cx), "launch", "it waits");
    server.say(Event::Status(support::world::connected(10)));
    poke(&session, cx);
    answer_workspaces(&server, &session, vec![workspace("acme")], cx);
    assert_eq!(stage(&view, cx), "main");
    assert_eq!(place(&shell(&view, cx), cx), Some(Place::NewWorkspace));
    previewed(cx);
}

#[gpui::test]
fn signed_out_a_link_opens_onboardings_join_step(cx: &mut TestAppContext) {
    let api = previews();
    let (view, _server, _session, cx) = main_view(&api, cx);
    let main = view.read_with(cx, |v, _| match v.stage() {
        Stage::Main(m) => m.clone(),
        _ => panic!("not the main view"),
    });
    main.update(cx, |_, cx| cx.emit(MainEvent::SignOut));
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::SignIn);
    open_urls(&view, &[link(&api)], cx);
    assert_eq!(step(&view, cx), Step::Join);
    let join = onboarding(&view, cx).read_with(cx, |o, _| o.join_view().unwrap());
    assert_eq!(
        join.read_with(cx, |j, _| j.model().phase()),
        JoinPhase::Preview
    );
}

/// The join of [`CODE`] on its way: its command.
fn accepted(server: &TestServer) -> kizuna_session::CommandId {
    server
        .sent(|c| matches!(c, Command::Directory(DirectoryCommand::AcceptInvite { .. })))
        .expect("the join went")
}

#[gpui::test]
fn a_link_handed_mid_join_opens_once_the_join_fails(cx: &mut TestAppContext) {
    let api = previews();
    let (view, server, session, cx) = main_view(&api, cx);
    open_urls(&view, &[link(&api)], cx);
    previewed(cx);
    activate(cx, "enter");
    let asked = accepted(&server);
    open_urls(&view, &[link(&api)], cx);
    let busy = ApiError::new(ErrorCode::Unavailable, "The server is busy.");
    server.say(Event::Reply(asked, Err(busy.into())));
    poke(&session, cx);
    // The link that waited is looked up again, its preview showing.
    previewed(cx);
}

#[gpui::test]
fn a_link_handed_mid_join_is_said_once_the_join_succeeds(cx: &mut TestAppContext) {
    let api = previews();
    let (view, server, session, cx) = main_view(&api, cx);
    open_urls(&view, &[link(&api)], cx);
    previewed(cx);
    activate(cx, "enter");
    let _ = accepted(&server);
    open_urls(&view, &[link(&api)], cx);
    joined(&server, &session, cx);
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    let said = said.unwrap_or_default();
    assert!(
        said.contains("Another invite link came in: 8XK2-PQ7M-4D9R"),
        "not lost: {said}"
    );
}

#[gpui::test]
fn a_link_handed_while_a_dialog_is_open_closes_it_first(cx: &mut TestAppContext) {
    let api = previews();
    let (view, _server, _session, cx) = main_view(&api, cx);
    cx.simulate_keystrokes("secondary-n");
    cx.run_until_parked();
    let open = |cx: &mut VisualTestContext| {
        find(&snapshot(cx), "Dialog", |l| l == "New message").is_some()
    };
    assert!(open(cx), "{}", snapshot(cx).root.outline());
    open_urls(&view, &[link(&api)], cx);
    assert!(!open(cx), "closed first");
    previewed(cx);
}

#[gpui::test]
fn a_link_handed_while_a_new_account_waits_for_its_list_opens_the_join_step(
    cx: &mut TestAppContext,
) {
    let api = Api::start(|method, path, body| match (method, path) {
        ("POST", "/v1/identity/username") => api::kept(
            &body
                .split('"')
                .nth(3)
                .map_or_else(String::new, str::to_owned),
        ),
        ("GET", p) if p == format!("/v1/invites/{CODE}") => api::preview(CODE, NOW_MS + 6 * DAY_MS),
        _ => (404, "{}".to_owned()),
    });
    let (session, server) = session_at(&api, false, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let waiting = |view: &Entity<AppView>, cx: &mut VisualTestContext| {
        onboarding(view, cx).read_with(cx, |o, _| o.waiting_for_workspaces())
    };
    assert!(waiting(&view, cx), "the username chosen, the list not in");
    open_urls(&view, &[link(&api)], cx);
    assert_eq!(step(&view, cx), Step::Join);
    assert!(!waiting(&view, cx), "the wait is over");
    support::wait(kizuna_desktop::timing::WORKSPACES_WAIT, cx);
    assert_eq!(step(&view, cx), Step::Join, "the join screen stays");
    let join = onboarding(&view, cx).read_with(cx, |o, _| o.join_view().unwrap());
    assert_eq!(
        join.read_with(cx, |j, _| j.model().phase()),
        JoinPhase::Preview
    );
}
