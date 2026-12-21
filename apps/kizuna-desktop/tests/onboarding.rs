//! Onboarding's last steps, headless (S19, V4.12): a new account chooses its username (kept by
//! the server, which has the last word: taken says so beside the field) and gets the first run;
//! someone whose workspaces come back empty gets it too, at launch or once the list is in; the
//! first run's cards are one Tab stop whose arrows choose (Discover is reached, coming soon,
//! never chosen); creating a workspace there opens it. Accessibility baselines, and the first
//! run is a region a connection update never redraws. The server is a test's: the engine's
//! side a `TestServer`, the HTTP side an `Api` on a loopback port.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::TestAppContext;
use kizuna_client_view::onboarding::{Choice, username};
use kizuna_desktop::onboarding::Step;
use kizuna_feature_onboarding::names::{FIRST_RUN_VIEW, JOIN_VIEW};
use kizuna_feature_workspaces::names::NEW_WORKSPACE_VIEW;
use kizuna_session::{Command, DirectoryCommand, DirectoryReply, Event, RenderCounts, Reply};
use support::api::{self, Api};
use support::arrival::{
    answer_workspaces, connected_window, focused, onboarding, outline, session_at, step, tab_to,
};
use support::world::{connected, id, shell, workspace};
use support::{baseline, find, poke, snapshot, stage};

const USERNAME: &str = "/v1/identity/username";
/// Ada, the test person.
const ADA: &str = "00000000-0000-7000-8000-000000000001";

/// An API that keeps any username.
fn keeps() -> Api {
    Api::start(|method, path, body| match (method, path) {
        ("POST", USERNAME) => {
            let name = body
                .split('"')
                .nth(3)
                .map_or_else(String::new, str::to_owned);
            api::kept(&name)
        }
        _ => (404, "{}".to_owned()),
    })
}

#[gpui::test]
fn a_new_account_chooses_its_username_then_gets_started(cx: &mut TestAppContext) {
    let api = keeps();
    let (session, server) = session_at(&api, false, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    assert_eq!(step(&view, cx), Step::Username);
    assert!(
        focused("TextInput", "Username", cx),
        "the field has the keys"
    );
    let tree = snapshot(cx);
    assert!(
        find(&tree, "List", |l| l == "Username rules").is_some(),
        "{}",
        tree.root.outline()
    );
    baseline::check("onboarding-username", &outline(cx));

    // The proposal kept as it is.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent: Vec<String> = api
        .bodies(USERNAME)
        .iter()
        .map(|b| b.split_whitespace().collect())
        .collect();
    assert_eq!(sent, [r#"{"username":"ada"}"#]);
    let confirmed = session.read_with(cx, |s, _| {
        s.account().is_some_and(|a| a.principal.username_confirmed)
    });
    assert!(confirmed, "the session knows");
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("You're @ada."));

    // The list isn't in yet: the main view, until it comes back empty (a new account has no
    // workspace): the first run.
    assert_eq!(stage(&view, cx), "main", "nothing shown before it is known");
    answer_workspaces(&server, &session, Vec::new(), cx);
    assert_eq!(step(&view, cx), Step::FirstRun);
    assert!(
        focused("RadioButton", "Create a workspace", cx),
        "{}",
        snapshot(cx).root.outline()
    );
    baseline::check("onboarding-first-run", &outline(cx));

    tab_to("TextInput", "Workspace name", cx);
    cx.simulate_input("Tea Circle");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let create = |c: &Command| {
        matches!(
            c,
            Command::Directory(DirectoryCommand::CreateWorkspace { .. })
        )
    };
    let asked = server.sent(create).expect("the create went");
    let made = Reply::Directory(DirectoryReply::WorkspaceCreated(workspace("tea")));
    server.say(Event::Reply(asked, Ok(made)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    let nav = shell(&view, cx).read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
}

#[gpui::test]
fn a_taken_username_says_so_and_nothing_moves_on(cx: &mut TestAppContext) {
    let api = Api::start(|_, path, _| match path {
        USERNAME => api::refused(409, "username_taken", "That username is taken."),
        _ => (404, "{}".to_owned()),
    });
    let (session, server) = session_at(&api, false, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    // A rule broken never reaches the server.
    cx.simulate_keystrokes("backspace backspace");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(api.bodies(USERNAME).is_empty(), "checked here first");
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("Use 3 to 32 characters."));

    cx.simulate_input("da");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(api.bodies(USERNAME).len(), 1);
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(said.as_deref(), Some("That username is taken."));
    assert_eq!(step(&view, cx), Step::Username);
    let confirmed = session.read_with(cx, |s, _| {
        s.account().is_some_and(|a| a.principal.username_confirmed)
    });
    assert!(!confirmed);
}

#[gpui::test]
fn an_empty_list_at_launch_opens_the_first_run(cx: &mut TestAppContext) {
    let api = keeps();
    let (session, server) = session_at(&api, true, cx);
    let (view, cx) = support::window(&session, cx);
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
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "launch", "waiting for the workspaces");
    answer_workspaces(&server, &session, Vec::new(), cx);
    assert_eq!(step(&view, cx), Step::FirstRun);
}

#[gpui::test]
fn the_main_view_gives_way_once_the_list_comes_back_empty(cx: &mut TestAppContext) {
    let api = keeps();
    let (session, server) = session_at(&api, true, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    assert_eq!(stage(&view, cx), "main", "opened before the list was in");
    answer_workspaces(&server, &session, Vec::new(), cx);
    assert_eq!(step(&view, cx), Step::FirstRun);
}

#[gpui::test]
fn some_workspaces_keep_the_main_view(cx: &mut TestAppContext) {
    let api = keeps();
    let (session, server) = session_at(&api, true, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    answer_workspaces(&server, &session, vec![workspace("acme")], cx);
    assert_eq!(stage(&view, cx), "main");
    // Later empty (the last one left): the main view stays; the rail's tile makes one.
    session.update(cx, |s, cx| s.refresh_workspaces(cx));
    cx.run_until_parked();
    answer_workspaces(&server, &session, Vec::new(), cx);
    assert_eq!(stage(&view, cx), "main");
}

/// The sign-in's notice (why the session ended), while it shows.
fn sign_in_notice(
    view: &gpui::Entity<kizuna_desktop::app_view::AppView>,
    cx: &mut gpui::VisualTestContext,
) -> Option<String> {
    let o = onboarding(view, cx);
    let sign_in = o.read_with(cx, |o, _| o.sign_in_view().expect("the sign-in"));
    sign_in.read_with(cx, |s, _| s.notice().map(ToString::to_string))
}

/// A new account's Continue, answered `answer`: the session ends and the sign-in says
/// `notice`, not beside the field.
fn ends_at_the_sign_in(status: u16, code: &'static str, notice: &str, cx: &mut TestAppContext) {
    let api = Api::start(move |_, path, _| match path {
        USERNAME => api::refused(status, code, "The server's words."),
        _ => (404, "{}".to_owned()),
    });
    let (session, server) = session_at(&api, false, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(api.bodies(USERNAME).len(), 1);
    assert_eq!(step(&view, cx), Step::SignIn, "{code}");
    assert!(
        session.read_with(cx, |s, _| s.account().is_none()),
        "{code}"
    );
    assert_eq!(sign_in_notice(&view, cx).as_deref(), Some(notice));
}

#[gpui::test]
fn a_session_the_server_no_longer_takes_ends_at_the_sign_in(cx: &mut TestAppContext) {
    ends_at_the_sign_in(401, "unauthenticated", username::SIGNED_OUT, cx);
}

#[gpui::test]
fn a_token_it_no_longer_takes_ends_at_the_sign_in(cx: &mut TestAppContext) {
    ends_at_the_sign_in(401, "invalid_token", username::SIGNED_OUT, cx);
}

#[gpui::test]
fn a_turned_off_account_says_so_at_the_sign_in(cx: &mut TestAppContext) {
    ends_at_the_sign_in(403, "account_disabled", username::DISABLED, cx);
}

#[gpui::test]
fn the_menus_sign_out_works_in_onboardings_last_steps(cx: &mut TestAppContext) {
    let api = keeps();
    let (session, server) = session_at(&api, false, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    assert_eq!(step(&view, cx), Step::Username);
    cx.dispatch_action(kizuna_desktop::menus::SignOut);
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::SignIn);
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    assert_eq!(sign_in_notice(&view, cx), None, "the person's own choice");
}

/// The first run for Ada (her list came back empty).
fn first_run<'a>(
    api: &Api,
    cx: &'a mut TestAppContext,
) -> (
    gpui::Entity<kizuna_desktop::app_view::AppView>,
    support::TestServer,
    gpui::Entity<kizuna_session::Session>,
    &'a mut gpui::VisualTestContext,
) {
    let (session, server) = session_at(api, true, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    answer_workspaces(&server, &session, Vec::new(), cx);
    assert_eq!(step(&view, cx), Step::FirstRun);
    (view, server, session, cx)
}

#[gpui::test]
fn the_cards_are_one_tab_stop_and_discover_is_coming_soon(cx: &mut TestAppContext) {
    let api = keeps();
    let (view, _server, _session, cx) = first_run(&api, cx);
    let screen = onboarding(&view, cx).read_with(cx, |o, _| o.first_run_view().unwrap());
    assert!(focused("RadioButton", "Create a workspace", cx));

    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert_eq!(screen.read_with(cx, |s, _| s.choice()), Choice::Join);
    assert!(focused("RadioButton", "Join with an invite", cx));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "TextInput", |l| l == "Invite link or code").is_some(),
        "the join shows under the cards:\n{}",
        tree.root.outline()
    );
    assert!(find(&tree, "TextInput", |l| l == "Workspace name").is_none());

    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert!(
        focused("RadioButton", "Discover communities", cx),
        "reached"
    );
    assert_eq!(
        screen.read_with(cx, |s, _| s.choice()),
        Choice::Join,
        "coming soon: not chosen"
    );
    let tree = snapshot(cx);
    let soon = tree
        .root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref() == Some("Coming soon"));
    assert!(soon, "{}", tree.root.outline());

    // One Tab stop: Tab leaves the cards for the form.
    cx.simulate_keystrokes("left");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(focused("TextInput", "Invite link or code", cx));
}

#[gpui::test]
fn a_connection_update_never_redraws_the_first_run(cx: &mut TestAppContext) {
    let api = keeps();
    let (_view, server, session, cx) = first_run(&api, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(FIRST_RUN_VIEW), "drawn: {drawn:?}");
    assert!(drawn.contains_key(NEW_WORKSPACE_VIEW), "drawn: {drawn:?}");
    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn: Vec<&str> = counts.since(&before).into_keys().collect();
    for region in [FIRST_RUN_VIEW, NEW_WORKSPACE_VIEW, JOIN_VIEW] {
        assert!(!redrawn.contains(&region), "{region} redrawn: {redrawn:?}");
    }
}
