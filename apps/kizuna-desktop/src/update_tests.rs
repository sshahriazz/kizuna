//! Slice 2.2's checks: "Update Kizuna" replaces whatever the window shows,
//! takes the keys, and is reachable from Go to a screen. Windowless (GPUI's
//! test platform).

use gpui::{Entity, TestAppContext, VisualTestContext};

use crate::app_view::AppView;
use crate::launch::{self, Outcome};
use crate::update::UpdateNotice;

fn notice() -> UpdateNotice {
    UpdateNotice {
        current: "0.1.0".into(),
        required: "0.3.0".into(),
        release_url: "https://example.com/releases".into(),
    }
}

fn launching(cx: &mut TestAppContext) -> (Entity<AppView>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::init(cx);
        cx.set_reduce_motion(true);
        launch::set_outcome(Outcome::Stuck, cx);
    });
    let (view, cx) = cx.add_window_view(|window, cx| AppView::launching(None, true, window, cx));
    cx.run_until_parked();
    (view, cx)
}

/// Asked for during the launch, it ends the launch screen and shows alone,
/// with "Get the update" focused.
#[gpui::test]
fn update_required_replaces_the_launch_screen_and_takes_the_keys(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx);
    assert!(view.read_with(cx, |v, _| v.launch_view().is_some()));
    view.update_in(cx, |v, window, cx| v.require_update(notice(), window, cx));
    cx.run_until_parked();

    assert!(view.read_with(cx, |v, _| v.launch_view().is_none()));
    let update = view.read_with(cx, |v, _| v.update_view()).expect("shown");
    assert!(cx.debug_bounds("app.update:populated").is_some(), "drawn");
    assert!(cx.debug_bounds("update").is_some());
    assert!(cx.debug_bounds("launch").is_none(), "nothing else is drawn");
    assert!(cx.debug_bounds("status-bar").is_none(), "nor the shell");
    let first = update.read_with(cx, |u, _| u.first_focus().clone());
    assert!(cx.update(|window, _| first.is_focused(window)));
    assert_eq!(
        update.read_with(cx, |u, _| u.notice().title()),
        "Update to 0.3.0"
    );
}

/// Go to a screen shows it (with a sample notice); going elsewhere leaves it.
#[gpui::test]
fn go_to_a_screen_reaches_it_and_leaves_it(cx: &mut TestAppContext) {
    let (view, cx) = launching(cx);
    assert!(view.update_in(cx, |v, window, cx| v.show_screen("app.update", window, cx)));
    cx.run_until_parked();
    let shown = view.read_with(cx, |v, _| v.update_view()).expect("shown");
    assert_eq!(
        shown.read_with(cx, |u, _| u.notice().clone()),
        UpdateNotice::sample()
    );
    assert!(view.update_in(cx, |v, window, cx| v.show_screen("shell.main", window, cx)));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.update_view().is_none()));
    assert!(cx.debug_bounds("update").is_none());
}

/// A server that turns this build away a second after start, and counts
/// Retry (slice 2.3's live connection, scripted).
struct TooOld {
    at: std::time::Instant,
    said: bool,
    retries: std::rc::Rc<std::cell::Cell<u32>>,
}

impl kizuna_session::Backend for TooOld {
    fn send(&mut self, _: kizuna_session::Command, _: std::time::Instant) -> u64 {
        1
    }

    fn resend(&mut self, _: u64, _: kizuna_session::Command, _: std::time::Instant) {}

    fn poll(&mut self, now: std::time::Instant) -> Vec<kizuna_session::Event> {
        if self.said || now < self.at {
            return Vec::new();
        }
        self.said = true;
        vec![kizuna_session::Event::UpdateRequired {
            min_client_version: "0.3.0".into(),
            release_url: "https://example.com/releases".into(),
        }]
    }

    fn next_wake(&self) -> Option<std::time::Instant> {
        (!self.said).then_some(self.at)
    }

    fn status(&self) -> kizuna_session::Status {
        kizuna_session::Status::Connecting
    }

    fn retry_now(&mut self, _: std::time::Instant) {
        self.retries.set(self.retries.get() + 1);
    }
}

/// The live connection's "update required" shows the update screen, and
/// the launch screen's Retry asks the connection to try again now.
#[gpui::test]
fn the_connection_turning_this_build_away_shows_the_update(cx: &mut TestAppContext) {
    let retries = std::rc::Rc::new(std::cell::Cell::new(0));
    let (view, cx) = {
        let retries = retries.clone();
        cx.update(move |cx| {
            crate::init(cx);
            let at = cx.background_executor().now() + std::time::Duration::from_secs(10);
            kizuna_session::init(
                Box::new(TooOld {
                    at,
                    said: false,
                    retries,
                }),
                cx,
            );
            cx.set_reduce_motion(true);
            launch::set_outcome(Outcome::Normal, cx);
        });
        let (view, cx) =
            cx.add_window_view(|window, cx| AppView::launching(None, true, window, cx));
        cx.run_until_parked();
        (view, cx)
    };
    // Still connecting after 5 s: Retry.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(6));
    cx.run_until_parked();
    let launch = view
        .read_with(cx, |v, _| v.launch_view())
        .expect("launching");
    launch.update(cx, |_, cx| cx.emit(launch::LaunchEvent::Retry));
    cx.run_until_parked();
    assert_eq!(retries.get(), 1);
    assert!(view.read_with(cx, |v, _| v.update_view().is_none()));

    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    cx.run_until_parked();
    let update = view.read_with(cx, |v, _| v.update_view()).expect("shown");
    assert_eq!(
        update.read_with(cx, |u, _| u.notice().title()),
        "Update to 0.3.0"
    );
}
