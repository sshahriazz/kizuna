//! The window from launch to its first screen, headless (GPUI's test platform): the sample
//! once it connects; a live session waiting for its connection, then "Taking longer than
//! usual." with Try again and Work offline, under the Kizuna mark, which stays centred and
//! still; the workspaces waited for until the server answers; "Update required" (always, naming
//! a version only when it is newer; its button only for a safe link; Quit quits); the server
//! ending the session; signing out. Keys always have a place to go (K5).

#![allow(clippy::unwrap_used)] // helpers outside #[test] functions too

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Bounds, Entity, Focusable as _, Pixels, TestAppContext, VisualTestContext, size};
use kizuna_client_core::backend::SessionStart;
use kizuna_desktop::app_view::{AppView, Stage, signed_out_text};
use kizuna_desktop::launch::{LaunchEvent, LaunchScreen, Step};
use kizuna_desktop::main_view::MainEvent;
use kizuna_desktop::menus::Quit;
use kizuna_desktop::onboarding::{Onboarding, Phase, Step as OnboardingStep};
use kizuna_desktop::timing::SLOW_LAUNCH;
use kizuna_session::{
    Command, DirectoryCommand, DirectoryReply, Event, PersonId, Reply, ServerInfo, SignedOutReason,
    Status, WorkspacePolicy,
};
use kizuna_ui_kit::ActiveTheme as _;
use support::{activate, find, poke, signed_in, snapshot, stage, wait, window};

/// The signed-in test person ("Ada", as `init_as_server` signs in).
const ADA: &str = "00000000-0000-7000-8000-000000000001";

fn launch_screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<LaunchScreen> {
    view.read_with(cx, |v, _| match v.stage() {
        Stage::Launch(screen) => screen.clone(),
        _ => panic!("not launching"),
    })
}

fn onboarding(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<Onboarding> {
    view.read_with(cx, |v, _| match v.stage() {
        Stage::Onboarding(o) => o.clone(),
        _ => panic!("not onboarding"),
    })
}

/// The launch's step running now.
fn step(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<Step> {
    launch_screen(view, cx).read_with(cx, |s, _| s.launch().current())
}

fn is_slow(view: &Entity<AppView>, cx: &mut VisualTestContext) -> bool {
    launch_screen(view, cx).read_with(cx, |s, _| s.launch().is_slow())
}

/// Whether the screen showing has keyboard focus where it says keys start.
fn focused_in(view: &Entity<AppView>, cx: &mut VisualTestContext) -> bool {
    let shown = view.read_with(cx, |v, cx| match v.stage() {
        Stage::Launch(s) => s.focus_handle(cx),
        Stage::Main(m) => m.focus_handle(cx),
        Stage::Update(u) => u.focus_handle(cx),
        Stage::Onboarding(o) => o.focus_handle(cx),
    });
    cx.update(|window, _| shown.is_focused(window))
}

fn connected() -> Event {
    Event::Status(Status::Connected {
        rtt: Duration::ZERO,
    })
}

#[gpui::test]
fn the_sample_opens_the_main_view_once_connected(cx: &mut TestAppContext) {
    support::kit(cx);
    let session = cx.update(kizuna_session::init_mock);
    let (view, cx) = window(&session, cx);
    assert_eq!(stage(&view, cx), "launch");
    assert_eq!(step(&view, cx), Some(Step::Connect));
    assert!(focused_in(&view, cx), "the launch screen has the keys");

    // The sample connects after a moment.
    wait(Duration::from_millis(400), cx);
    assert_eq!(stage(&view, cx), "main");
    assert!(focused_in(&view, cx), "the main view has the keys");
}

#[gpui::test]
fn a_slow_connection_offers_try_again_then_work_offline(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, _server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    assert_eq!(step(&view, cx), Some(Step::Connect));
    assert!(!is_slow(&view, cx));

    wait(SLOW_LAUNCH, cx);
    assert!(is_slow(&view, cx), "taking longer than usual");

    // Try again: the wait starts over.
    let screen = launch_screen(&view, cx);
    screen.update(cx, |_, cx| cx.emit(LaunchEvent::Retry));
    cx.run_until_parked();
    assert!(!is_slow(&view, cx));
    assert_eq!(step(&view, cx), Some(Step::Connect));
    wait(SLOW_LAUNCH, cx);
    assert!(is_slow(&view, cx));

    // Work offline: the app opens on what this device saved; the connection keeps trying.
    screen.update(cx, |_, cx| cx.emit(LaunchEvent::WorkOffline));
    cx.run_until_parked();
    assert_eq!(stage(&view, cx), "main");
    assert!(focused_in(&view, cx));
}

/// Where the Kizuna mark is drawn now.
fn mark_bounds(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds("kizuna-mark").expect("the mark is drawn")
}

#[gpui::test]
fn the_mark_is_centred_above_the_status_stays_still_and_is_not_read_out(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, _server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    assert_eq!(step(&view, cx), Some(Step::Connect));
    let side = cx.update(|_, cx| cx.theme().size.mark);
    let viewport = cx.update(|window, _| window.viewport_size());
    let at = mark_bounds(cx);
    assert_eq!(at.size, size(side, side), "at size-mark");
    let off = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b) / 2.0).abs();
    assert!(
        off(at.center().x, viewport.width) < 1.0,
        "centred across: {at:?} in {viewport:?}"
    );
    assert!(
        off(at.center().y, viewport.height) < 1.0,
        "centred down: {at:?} in {viewport:?}"
    );

    // "Taking longer than usual" comes in under it; the mark doesn't move.
    wait(SLOW_LAUNCH, cx);
    assert!(is_slow(&view, cx));
    assert_eq!(mark_bounds(cx), at, "the mark stays where it is");

    // Decoration: the window already says Kizuna.
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Image", |_| true).is_none(),
        "no image in the tree"
    );
}

#[gpui::test]
fn connecting_opens_the_main_view(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    assert_eq!(stage(&view, cx), "launch");

    server.say(connected());
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
}

#[gpui::test]
fn a_signed_in_connection_waits_for_the_workspaces(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);

    server.say(connected());
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(PersonId::parse(ADA).unwrap()),
        start: SessionStart::New,
        presence_kept: false,
    }));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "launch");
    assert_eq!(step(&view, cx), Some(Step::Workspaces));
    let asked = server
        .sent(|c| matches!(c, Command::Directory(DirectoryCommand::FetchMyWorkspaces)))
        .expect("the workspaces were asked for");

    // Anything else the server says doesn't end the wait.
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "launch");

    // Their answer does (none: the first run, S19's; see `onboarding.rs`).
    server.say(Event::Reply(
        asked,
        Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![support::world::workspace("acme")],
            policy: WorkspacePolicy {
                admins_only: false,
                may_create: true,
            },
        })),
    ));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    assert!(focused_in(&view, cx), "the main view has the keys");
}

#[gpui::test]
fn the_workspaces_that_dont_come_can_be_left_behind(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    server.say(connected());
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(PersonId::parse(ADA).unwrap()),
        start: SessionStart::New,
        presence_kept: false,
    }));
    poke(&session, cx);
    assert_eq!(step(&view, cx), Some(Step::Workspaces));

    // Work offline still opens the app.
    let screen = launch_screen(&view, cx);
    screen.update(cx, |_, cx| cx.emit(LaunchEvent::WorkOffline));
    cx.run_until_parked();
    assert_eq!(stage(&view, cx), "main");
}

#[gpui::test]
fn update_required_replaces_the_window(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);

    server.say(Event::UpdateRequired {
        min_client_version: "9.0.0".into(),
        release_url: "https://example.org/releases".into(),
    });
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "update");
    let title = view.read_with(cx, |v, cx| match v.stage() {
        Stage::Update(u) => u.read(cx).notice().title(),
        _ => String::new(),
    });
    assert_eq!(title, "Update to 9.0.0");
    assert!(focused_in(&view, cx), "Get the update has the keys");

    // It stays, whatever else the server says.
    server.say(Event::SignedOut(SignedOutReason::Expired));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "update");
}

/// The server also asks for an update when this build's protocol is too old, naming a version
/// that isn't newer (its own, or older): the screen still shows, since the connection stops
/// trying, but names no version (a hostile server can't dress a downgrade up as an update).
#[gpui::test]
fn update_required_for_this_build_or_older_names_no_version(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    let quit = Rc::new(Cell::new(false));
    let quitting = Rc::clone(&quit);
    cx.update(|_, cx| {
        cx.on_action(move |_: &Quit, _| quitting.set(true));
    });

    server.say(Event::UpdateRequired {
        min_client_version: kizuna_build_info::VERSION.into(),
        release_url: "https://example.org/releases".into(),
    });
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "update", "the connection waits for it");
    let notice = view.read_with(cx, |v, cx| match v.stage() {
        Stage::Update(u) => u.read(cx).notice().clone(),
        _ => panic!("not the update screen"),
    });
    assert_eq!(notice.title(), "Update Kizuna");
    assert!(
        notice
            .body()
            .starts_with("This server needs a newer version of Kizuna")
    );
    assert!(
        !notice
            .body()
            .contains(&format!("to {}", kizuna_build_info::VERSION))
    );

    // Tab to Quit, which quits the app (its own Quit, as the menu's).
    let tree = snapshot(cx);
    assert!(find(&tree, "Button", |l| l == "Get the update").is_some_and(|n| n.focused));
    cx.simulate_keystrokes("tab");
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Quit").is_some_and(|n| n.focused),
        "{}",
        tree.root.outline()
    );
    activate(cx, "enter");
    assert!(quit.get(), "Quit quits");
}

#[gpui::test]
fn update_required_offers_only_a_safe_link(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);

    server.say(Event::UpdateRequired {
        min_client_version: "9.0.0".into(),
        release_url: "\\\\evil\\share\\kizuna.exe".into(),
    });
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "update");
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Get the update").is_none(),
        "no button for a link that isn't safe to open"
    );
    assert!(find(&tree, "Button", |l| l == "Quit").is_some());
    assert!(focused_in(&view, cx), "Quit has the keys");
    assert_eq!(cx.opened_url(), None);
}

#[gpui::test]
fn the_server_ending_the_session_opens_sign_in_saying_why(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    server.say(connected());
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");

    server.say(Event::SignedOut(SignedOutReason::Expired));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "onboarding");
    let onboarding = onboarding(&view, cx);
    let sign_in = onboarding.read_with(cx, |o, _| {
        assert_eq!(o.step(), OnboardingStep::SignIn);
        o.sign_in_view().unwrap()
    });
    sign_in.read_with(cx, |s, _| {
        assert_eq!(s.phase(), &Phase::Ready);
        assert_eq!(
            s.notice().map(ToString::to_string).as_deref(),
            Some(signed_out_text(SignedOutReason::Expired))
        );
    });
    assert!(focused_in(&view, cx), "Sign in has the keys");
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    // Read out as the screen opens: a polite live region named by the words.
    let why = signed_out_text(SignedOutReason::Expired);
    assert!(find(&snapshot(cx), "Status", |l| l == why).is_some());
}

#[gpui::test]
fn signing_out_opens_sign_in(cx: &mut TestAppContext) {
    support::kit(cx);
    let (session, server) = signed_in(cx);
    let (view, cx) = window(&session, cx);
    server.say(connected());
    poke(&session, cx);
    let main = view.read_with(cx, |v, _| match v.stage() {
        Stage::Main(m) => m.clone(),
        _ => panic!("not the main view"),
    });

    main.update(cx, |_, cx| cx.emit(MainEvent::SignOut));
    cx.run_until_parked();
    assert_eq!(stage(&view, cx), "onboarding");
    let step = onboarding(&view, cx).read_with(cx, |o, _| o.step());
    assert_eq!(step, OnboardingStep::SignIn);
    assert!(session.read_with(cx, |s, _| s.account().is_none()));
    assert!(focused_in(&view, cx));
}
