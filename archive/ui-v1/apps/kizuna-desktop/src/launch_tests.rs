//! Slice 1.12's checks: the launch screen covers the window until the app
//! is ready, never longer than the work plus the intro, and never leaves
//! anyone stuck. Windowless (GPUI's test platform), on the test clock.

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_session::{Network, Status};

use crate::app_view::AppView;
use crate::launch::{
    self, EXIT, INTRO, LaunchEvent, LaunchScreen, Outcome, SLOW_AFTER, SLOW_EXTRA, STATUS_AFTER,
    Step, TAILS,
};

fn wait(cx: &mut VisualTestContext, d: Duration) {
    cx.executor().advance_clock(d);
    cx.run_until_parked();
}

/// The main window as the app opens it, with the connection doing `outcome`.
fn launching(
    cx: &mut TestAppContext,
    signed_in: bool,
    outcome: Outcome,
) -> (Entity<AppView>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(cx);
        cx.set_reduce_motion(true);
        launch::set_outcome(outcome, cx);
    });
    let (view, cx) =
        cx.add_window_view(|window, cx| AppView::launching(None, signed_in, window, cx));
    cx.run_until_parked();
    (view, cx)
}

fn screen(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<Entity<LaunchScreen>> {
    view.read_with(cx, |v, _| v.launch_view())
}

fn status(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<&'static str> {
    let screen = screen(view, cx)?;
    cx.update(|_, cx| screen.read(cx).status(cx))
}

fn slow(view: &Entity<AppView>, cx: &mut VisualTestContext) -> bool {
    screen(view, cx).is_some_and(|s| s.read_with(cx, |s, _| s.is_slow()))
}

fn steps(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Vec<(Step, bool)> {
    screen(view, cx).map_or_else(Vec::new, |s| {
        s.read_with(cx, |s, _| {
            s.records()
                .iter()
                .map(|r| (r.step, r.took.is_some()))
                .collect()
        })
    })
}

fn emit(view: &Entity<AppView>, cx: &mut VisualTestContext, event: LaunchEvent) {
    let screen = screen(view, cx).expect("the launch screen");
    screen.update_in(cx, |s, window, cx| {
        if event == LaunchEvent::Retry {
            s.retry(window, cx);
        }
        cx.emit(event);
    });
    cx.run_until_parked();
}

/// Its first frame is the launch screen; the shell is built behind it once
/// connected (300 ms), and it hands over when the intro is over, after the
/// fade, with the shell taking the keys.
#[gpui::test]
fn a_normal_launch_hands_over_after_the_intro(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, true, Outcome::Normal);
    assert!(screen(&view, cx).is_some());
    assert!(cx.debug_bounds("app.launch:populated").is_some(), "drawn");
    assert!(view.read_with(cx, |v, _| v.shell_view().is_none()));
    assert_eq!(
        steps(&view, cx),
        [(Step::Session, true), (Step::Connect, false)]
    );

    wait(cx, Duration::from_millis(300));
    assert!(
        view.read_with(cx, |v, _| v.shell_view().is_some()),
        "built behind"
    );
    assert!(screen(&view, cx).is_some(), "the intro still plays");
    assert_eq!(
        steps(&view, cx),
        [
            (Step::Session, true),
            (Step::Connect, true),
            (Step::Workspaces, true)
        ]
    );
    assert_eq!(status(&view, cx), None, "quick launches say nothing");

    // Built, not drawn: a screen reader meets only the launch screen.
    cx.run_until_parked();
    assert!(cx.debug_bounds("status-bar").is_none(), "nothing behind it");

    wait(cx, INTRO + TAILS - Duration::from_millis(300));
    let leaving = screen(&view, cx).expect("fading out");
    assert!(leaving.read_with(cx, |s, _| s.is_leaving()));
    assert!(
        cx.debug_bounds("status-bar").is_some(),
        "the fade reveals the shell"
    );
    wait(cx, EXIT);
    assert!(screen(&view, cx).is_none(), "handed over");
    let shell_has_focus = cx.update(|window, cx| {
        let shell = view.read(cx).shell_view().expect("the shell");
        shell.read(cx).root_focus().is_focused(window)
    });
    assert!(shell_has_focus);
}

/// A slow connection: the status line shows after 0.6 s, and the screen
/// stays exactly as long as the work.
#[gpui::test]
fn a_slow_launch_says_what_it_is_doing(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, true, Outcome::Slow);
    wait(cx, STATUS_AFTER - Duration::from_millis(1));
    assert_eq!(status(&view, cx), None);
    wait(cx, Duration::from_millis(1));
    assert_eq!(status(&view, cx), Some("Connecting to the server…"));
    assert!(!slow(&view, cx));
    // Connected at 300 ms, then 2.5 s late.
    wait(cx, Duration::from_millis(300) + SLOW_EXTRA - STATUS_AFTER);
    assert!(screen(&view, cx).is_some_and(|s| s.read_with(cx, |s, _| s.is_leaving())));
    wait(cx, EXIT);
    assert!(screen(&view, cx).is_none());
}

/// Stuck: "Taking longer than usual" after 5 s, and it never hands over on
/// its own; Work offline opens the app (the connection keeps trying).
#[gpui::test]
fn a_stuck_launch_offers_a_way_out(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, true, Outcome::Stuck);
    wait(cx, SLOW_AFTER - Duration::from_millis(1));
    assert!(!slow(&view, cx));
    assert!(cx.debug_bounds("launch-slow").is_none());
    wait(cx, Duration::from_millis(1));
    assert!(slow(&view, cx));
    assert!(
        cx.debug_bounds("launch-slow").is_some(),
        "the way out is drawn"
    );

    wait(cx, Duration::from_secs(60));
    assert!(screen(&view, cx).is_some(), "still waiting, still offering");
    assert!(view.read_with(cx, |v, _| v.shell_view().is_none()));

    emit(&view, cx, LaunchEvent::WorkOffline);
    assert!(view.read_with(cx, |v, _| v.shell_view().is_some()));
    wait(cx, EXIT);
    assert!(screen(&view, cx).is_none(), "into the app");
}

/// Retry waits again from now, with whatever the connection now does.
#[gpui::test]
fn retry_waits_again_and_can_succeed(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, true, Outcome::Stuck);
    wait(cx, SLOW_AFTER);
    assert!(slow(&view, cx));

    // Still stuck: Retry hides the offer for another 5 s.
    emit(&view, cx, LaunchEvent::Retry);
    assert!(!slow(&view, cx));
    wait(cx, SLOW_AFTER);
    assert!(slow(&view, cx));

    // The connection comes good: Retry gets through.
    cx.update(|_, cx| launch::set_outcome(Outcome::Normal, cx));
    emit(&view, cx, LaunchEvent::Retry);
    assert!(view.read_with(cx, |v, _| v.shell_view().is_some()));
    wait(cx, EXIT);
    assert!(screen(&view, cx).is_none());
}

/// No network: the app opens at once (after the intro) on what is saved,
/// and says it is offline.
#[gpui::test]
fn offline_opens_at_once(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, true, Outcome::Offline);
    assert!(view.read_with(cx, |v, _| v.shell_view().is_some()));
    assert_eq!(
        cx.update(|_, cx| kizuna_session::status(cx)),
        Status::Offline
    );
    let network = cx.update(|_, cx| kizuna_session::session(cx).map(|s| s.read(cx).network()));
    assert_eq!(network, Some(Network::Offline));
    wait(cx, INTRO + TAILS + EXIT);
    assert!(screen(&view, cx).is_none());
}

/// Signed out: no connection to wait for; onboarding is built behind.
#[gpui::test]
fn signed_out_goes_to_onboarding(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, false, Outcome::Stuck);
    assert!(view.read_with(cx, |v, _| v.onboarding_view().is_some()));
    assert_eq!(
        steps(&view, cx),
        [(Step::Session, true), (Step::Workspaces, true)]
    );
    wait(cx, INTRO + TAILS + EXIT);
    assert!(screen(&view, cx).is_none());
}

/// Developer → Go to a screen holds it at "Taking longer than usual"; going
/// anywhere else takes it away. Replay launch plays it again.
#[gpui::test]
fn it_is_a_screen_and_can_be_replayed(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        cx.set_reduce_motion(true);
    });
    let (view, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
    cx.run_until_parked();
    assert!(screen(&view, cx).is_none(), "tests open the app directly");

    let shown = view.update_in(cx, |v, window, cx| v.show_screen("app.launch", window, cx));
    cx.run_until_parked();
    assert!(shown && slow(&view, cx));
    wait(cx, Duration::from_secs(30));
    assert!(screen(&view, cx).is_some(), "held");

    view.update_in(cx, |v, window, cx| {
        v.show_screen("people.member-list", window, cx)
    });
    cx.run_until_parked();
    assert!(screen(&view, cx).is_none());

    view.update_in(cx, |v, window, cx| {
        v.replay_launch(Outcome::Normal, window, cx)
    });
    cx.run_until_parked();
    assert!(screen(&view, cx).is_some());
    wait(cx, INTRO + TAILS + EXIT);
    assert!(screen(&view, cx).is_none());
    assert!(view.read_with(cx, |v, _| v.shell_view().is_some()));
}

/// The server ends the session while the app is still connecting (slice
/// 3.1: the kept session was revoked): it opens at sign-in, saying why,
/// instead of the shell.
#[gpui::test]
fn a_session_ended_while_launching_opens_at_sign_in(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx, true, Outcome::Stuck);
    view.update_in(cx, |v, window, cx| {
        v.session_ended(kizuna_session::SignedOutReason::Revoked, window, cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.shell_view().is_none()));
    let onboarding = view
        .read_with(cx, |v, _| v.onboarding_view())
        .expect("onboarding");
    let (step, notice) = onboarding.read_with(cx, |o, _| (o.step(), o.notice()));
    assert_eq!(step, kizuna_feature_onboarding::Step::SignIn);
    assert_eq!(
        notice.as_deref(),
        Some("You were signed out from another device. Sign in again.")
    );
    wait(cx, INTRO + TAILS + EXIT);
    assert!(screen(&view, cx).is_none(), "and it hands over");
}

/// From the shell: back to sign-in, saying why, at once.
#[gpui::test]
fn a_session_ended_in_the_shell_goes_back_to_sign_in(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        cx.set_reduce_motion(true);
    });
    let (view, cx) = cx.add_window_view(|window, cx| AppView::new(None, true, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |v, window, cx| {
        v.session_ended(kizuna_session::SignedOutReason::Expired, window, cx);
    });
    cx.run_until_parked();
    let onboarding = view
        .read_with(cx, |v, _| v.onboarding_view())
        .expect("onboarding");
    let (notice, heard) = onboarding.read_with(cx, |o, _| (o.notice(), o.announcement()));
    assert_eq!(notice, heard, "shown and said");
    assert!(notice.is_some_and(|n| n.contains("expired")));
}

/// Slice 3.3: when the session ends (revoked elsewhere, or signed out
/// here), what the device kept of the person is wiped; the device's own
/// state (pane sizes) stays.
#[gpui::test]
fn a_session_ended_wipes_the_account_s_local_state(cx: &mut TestAppContext) {
    use kizuna_client_core::prefs::Prefs;

    use crate::shell::{ORDER_KEY, RailOrder, SIZES_KEY};

    let dir = std::env::temp_dir().join(format!("kizuna-wipe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prefs = Prefs::at(&dir);
    prefs
        .save(SIZES_KEY, &kizuna_ui_kit::shell::PaneSizes::default())
        .expect("device state");
    let order = RailOrder {
        ids: vec!["w2".into(), "w1".into()],
    };
    prefs
        .account()
        .save(ORDER_KEY, &order)
        .expect("account state");

    cx.update(|cx| {
        crate::init(cx);
        cx.set_reduce_motion(true);
    });
    let kept = prefs.clone();
    let (view, cx) = cx.add_window_view(|window, cx| AppView::new(Some(kept), true, window, cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.shell_view().is_some()));
    view.update_in(cx, |v, window, cx| {
        v.session_ended(kizuna_session::SignedOutReason::Revoked, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(prefs.account().load::<RailOrder>(ORDER_KEY), None, "wiped");
    assert!(!dir.join("account").exists());
    assert!(
        prefs
            .load::<kizuna_ui_kit::shell::PaneSizes>(SIZES_KEY)
            .is_some(),
        "the device's state stays"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
