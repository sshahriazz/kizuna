//! Join by invite, headless (S19, V4.12; catalog 4.2): from the first run, a code is looked up
//! (the server's preview: the workspace, who invited you, how many, until when) before Accept
//! invite joins and the workspace opens; a code the server doesn't know says so beside the
//! field. Signed out, from the sign-in's "Join with an invite": accepting asks for an account,
//! the browser sign-in starts at once, and once signed in the invite is joined (someone with no
//! account goes from the link to the workspace in one flow). Accessibility baselines.

#![allow(clippy::unwrap_used)]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{ApiError, ErrorCode};
use kizuna_client_core::sign_in::Principal;
use kizuna_client_view::onboarding::JoinPhase;
use kizuna_desktop::app_view::{AppView, Stage};
use kizuna_desktop::main_view::MainEvent;
use kizuna_desktop::onboarding::{OnboardingEvent, Phase, Step};
use kizuna_session::{
    BackendError, Command, DirectoryCommand, DirectoryReply, Event, Reply, Session, StoredSession,
};
use support::api::{self, Api};
use support::arrival::{
    answer_workspaces, connected_window, focused, onboarding, outline, session_at, step, tab_to,
};
use support::world::{id, shell, workspace};
use support::{NOW_MS, TestServer, activate, baseline, find, poke, snapshot, stage};

const CODE: &str = "8XK2PQ7M4D9R";
const DAY_MS: i64 = 86_400_000;

/// An API that previews [`CODE`] (and knows no other), and keeps any username.
fn previews() -> Api {
    Api::start(|method, path, body| match (method, path) {
        ("POST", "/v1/identity/username") => {
            let name = body.split('"').nth(3).unwrap_or_default().to_owned();
            api::kept(&name)
        }
        ("GET", p) if p == format!("/v1/invites/{CODE}") => api::preview(CODE, NOW_MS + 6 * DAY_MS),
        ("GET", p) if p.starts_with("/v1/invites/") => api::refused(
            404,
            "unknown",
            "There's no invite with that code. Check it, or ask for a new link.",
        ),
        _ => (404, "{}".to_owned()),
    })
}

/// The join screen showing (on its own page, or inside the first run).
fn join_phase(view: &Entity<AppView>, cx: &mut VisualTestContext) -> JoinPhase {
    let o = onboarding(view, cx);
    let screen = o.read_with(cx, |o, cx| {
        o.join_view()
            .or_else(|| o.first_run_view().map(|f| f.read(cx).join().clone()))
            .expect("a join screen")
    });
    screen.read_with(cx, |s, _| s.model().phase())
}

/// The server answers the join of [`CODE`] with `answer`.
fn answer_join(
    server: &TestServer,
    session: &Entity<Session>,
    answer: Result<Reply, BackendError>,
    cx: &mut VisualTestContext,
) {
    let accept =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::AcceptInvite { .. }));
    let asked = server.sent(accept).expect("the join went");
    let Some(Command::Directory(DirectoryCommand::AcceptInvite { code })) = server.command(asked)
    else {
        panic!("a join");
    };
    assert_eq!(code, CODE);
    server.say(Event::Reply(asked, answer));
    poke(session, cx);
}

/// The server answers the join with "tea".
fn joined(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let tea = Reply::Directory(DirectoryReply::Joined(workspace("tea")));
    answer_join(server, session, Ok(tea), cx);
}

fn opened_tea(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    assert_eq!(stage(view, cx), "main");
    let nav = shell(view, cx).read_with(cx, |s, _| s.nav().clone());
    assert_eq!(nav.read_with(cx, |n, _| n.workspace()), Some(id("tea")));
}

#[gpui::test]
fn the_first_run_previews_an_invite_then_joins(cx: &mut TestAppContext) {
    let api = previews();
    let (session, server) = session_at(&api, true, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    answer_workspaces(&server, &session, Vec::new(), cx);
    assert_eq!(step(&view, cx), Step::FirstRun);
    cx.simulate_keystrokes("right");
    tab_to("TextInput", "Invite link or code", cx);

    // A code nobody made: beside the field, nothing joined.
    cx.simulate_input("ZZZZ-ZZZZ-ZZZZ");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(
        said.as_deref(),
        Some("There's no invite with that code. Check it, or ask for a new link.")
    );
    assert_eq!(join_phase(&view, cx), JoinPhase::Enter);

    for _ in 0.."ZZZZ-ZZZZ-ZZZZ".len() {
        cx.simulate_keystrokes("backspace");
    }
    cx.simulate_input("https://chat.example.org/invite/8xk2-pq7m-4d9r");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(join_phase(&view, cx), JoinPhase::Preview);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Group", |l| l == "Invite to Tea Circle").is_some(),
        "{}",
        tree.root.outline()
    );
    for line in ["Invited by Mei", "42 members · Invite expires in 6 days"] {
        assert!(
            tree.root
                .walk()
                .into_iter()
                .any(|(_, n)| n.label.as_deref() == Some(line)),
            "{line}:\n{}",
            tree.root.outline()
        );
    }
    assert!(focused("Button", "Accept invite", cx), "keys on Accept");
    baseline::check("onboarding-join-preview", &outline(cx));

    activate(cx, "enter");
    joined(&server, &session, cx);
    opened_tea(&view, cx);
}

/// Ada as the browser signs her in (`confirmed`: her username chosen before).
fn ada(confirmed: bool) -> StoredSession {
    StoredSession {
        token: "kzs_ada".into(),
        session_id: "s-ada".into(),
        device_id: "d-1".into(),
        principal: Principal {
            id: "00000000-0000-7000-8000-000000000001".into(),
            username: "ada".into(),
            username_confirmed: confirmed,
            display_name: "Ada".into(),
        },
    }
}

/// Signed out (from the main view), the sign-in's "Join with an invite" shows the join page.
fn signed_out_join<'a>(
    api: &Api,
    cx: &'a mut TestAppContext,
) -> (
    Entity<AppView>,
    Entity<Session>,
    TestServer,
    &'a mut VisualTestContext,
) {
    let (session, server) = session_at(api, true, cx);
    let (view, cx) = connected_window(&session, &server, cx);
    let main = view.read_with(cx, |v, _| match v.stage() {
        Stage::Main(m) => m.clone(),
        _ => panic!("not the main view"),
    });
    main.update(cx, |_, cx| cx.emit(MainEvent::SignOut));
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::SignIn);
    tab_to("Link", "Join with an invite", cx);
    activate(cx, "enter");
    assert_eq!(step(&view, cx), Step::Join);
    assert!(focused("TextInput", "Invite link or code", cx));
    (view, session, server, cx)
}

/// The invite looked up and accepted, signed out: "Sign in to join".
fn to_the_account_step(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    cx.simulate_input("8XK2-PQ7M-4D9R");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(join_phase(view, cx), JoinPhase::Preview);
    activate(cx, "enter");
    assert_eq!(join_phase(view, cx), JoinPhase::Account, "an account first");
    assert!(focused("Button", "Create an account", cx));
}

/// Create an account: the browser flow starts, and fails at once (the test's server has no
/// sign-in page; no browser opens). The sign-in says the invite still waits.
fn create_an_account(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    activate(cx, "enter");
    cx.run_until_parked();
    assert_eq!(step(view, cx), Step::SignIn);
    let sign_in = onboarding(view, cx).read_with(cx, |o, _| o.sign_in_view().unwrap());
    let (phase, joining) = sign_in.read_with(cx, |s, _| (s.phase().clone(), s.joining().cloned()));
    assert!(
        matches!(phase, Phase::Failed(_) | Phase::Cancelled { .. }),
        "{phase:?}"
    );
    assert_eq!(joining.as_deref(), Some("Tea Circle"));
    let tree = snapshot(cx);
    let says = |l: &str| l == "Signing in to join Tea Circle.";
    assert!(
        tree.root
            .walk()
            .into_iter()
            .any(|(_, n)| n.label.as_deref().is_some_and(says)),
        "{}",
        tree.root.outline()
    );
}

/// The browser comes back signed in as `account`.
fn signed_in(view: &Entity<AppView>, account: StoredSession, cx: &mut VisualTestContext) {
    let o = onboarding(view, cx);
    o.update(cx, |_, cx| cx.emit(OnboardingEvent::SignedIn(account)));
    cx.run_until_parked();
}

#[gpui::test]
fn signed_out_an_invite_asks_for_an_account_then_joins(cx: &mut TestAppContext) {
    let api = previews();
    let (view, session, server, cx) = signed_out_join(&api, cx);
    baseline::check("onboarding-join", &outline(cx));
    to_the_account_step(&view, cx);
    baseline::check("onboarding-join-account", &outline(cx));

    // Not now goes back to the invite; Accept again comes back here.
    tab_to("Button", "Not now", cx);
    activate(cx, "enter");
    assert_eq!(join_phase(&view, cx), JoinPhase::Preview);
    activate(cx, "enter");
    assert_eq!(join_phase(&view, cx), JoinPhase::Account);

    // The sign-in fails, the invite waits; signed in after all, it is joined.
    create_an_account(&view, cx);
    signed_in(&view, ada(true), cx);
    assert_eq!(step(&view, cx), Step::Join, "joining the invite now");
    assert!(session.read_with(cx, |s, _| s.account().is_some()));
    joined(&server, &session, cx);
    opened_tea(&view, cx);
}

#[gpui::test]
fn a_new_account_chooses_its_username_then_joins_the_invite(cx: &mut TestAppContext) {
    let api = previews();
    let (view, session, server, cx) = signed_out_join(&api, cx);
    to_the_account_step(&view, cx);
    create_an_account(&view, cx);
    signed_in(&view, ada(false), cx);
    assert_eq!(step(&view, cx), Step::Username, "the username first");
    let asked =
        |c: &Command| matches!(c, Command::Directory(DirectoryCommand::AcceptInvite { .. }));
    assert!(server.sent(asked).is_none(), "nothing joined yet");

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::Join, "then the invite");
    joined(&server, &session, cx);
    opened_tea(&view, cx);
}

#[gpui::test]
fn a_join_refused_after_signing_in_still_leads_on(cx: &mut TestAppContext) {
    let api = previews();
    let (view, session, server, cx) = signed_out_join(&api, cx);
    to_the_account_step(&view, cx);
    create_an_account(&view, cx);
    signed_in(&view, ada(true), cx);
    assert_eq!(step(&view, cx), Step::Join);

    let expired = ApiError::new(
        ErrorCode::Conflict,
        "This invite has expired. Ask Mei for a new one.",
    );
    answer_join(&server, &session, Err(BackendError::Api(expired)), cx);
    assert_eq!(step(&view, cx), Step::Join, "it says why, here");
    let said = session.read_with(cx, |s, _| s.announcement().map(|a| a.text.to_string()));
    assert_eq!(
        said.as_deref(),
        Some("This invite has expired. Ask Mei for a new one.")
    );

    // Not now: back to the link or code; Not now (or Esc) again: on, signed in (the list not
    // in yet: the main view, which knows what to do once it is).
    tab_to("Button", "Not now", cx);
    activate(cx, "enter");
    assert_eq!(join_phase(&view, cx), JoinPhase::Enter);
    assert!(focused("TextInput", "Invite link or code", cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(stage(&view, cx), "main", "never back to the sign-in");
    assert!(
        session.read_with(cx, |s, _| s.account().is_some()),
        "still signed in"
    );
}
