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
