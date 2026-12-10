//! Signing in against a fake server on a loopback port (it plays the identity server too):
//! signing in opens the browser (the test platform records the link), waits, and comes back
//! with a session when the "browser" returns to the app's loopback port; Cancel and Esc stop
//! the wait; a server that is down fails with Retry (C17's `TryAgain`); a sign-in page that
//! isn't at an https address never opens. Headless: no window opens, no real browser starts.

#![allow(clippy::unwrap_used)] // helpers outside #[test] functions too

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_engine::retry::Shown;
use kizuna_client_host_native::sign_in::Flow;
use kizuna_desktop::onboarding::{Phase, SignIn, SignInEvent};
use kizuna_desktop::timing::WORKER_POLL;
use kizuna_ui_kit::Dismiss;
use support::oidc::{Exchange, Fake, TOKEN, base64url};

type Heard = Rc<RefCell<Vec<SignInEvent>>>;

/// The sign-in screen for `base` in a headless window, and what it tells onboarding.
fn sign_in_window<'a>(
    base: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<SignIn>, Heard, &'a mut VisualTestContext) {
    support::kit(cx);
    let base = base.to_owned();
    let (view, cx) = cx.add_window_view(|_, cx| SignIn::new(base, None, None, None, cx));
    // Onboarding puts the keys on the screen's first control as it shows it.
    cx.update(|window, cx| window.focus(&view.read(cx).first_focus(), cx));
    let heard = Heard::default();
    let into = Rc::clone(&heard);
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &SignInEvent, _| {
            into.borrow_mut().push(event.clone());
        })
        .detach();
    });
    (view, heard, cx)
}

/// Runs the app until `done`: the sign-in's blocking work runs on threads of its own, looked
/// at every [`WORKER_POLL`].
fn run_until(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    for _ in 0..500 {
        cx.executor().advance_clock(WORKER_POLL);
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the sign-in never got there");
}

fn phase(view: &Entity<SignIn>, cx: &mut VisualTestContext) -> Phase {
    view.read_with(cx, |v, _| v.phase().clone())
}

/// Whether keys go where the sign-in says they start.
fn keys_at_start(view: &Entity<SignIn>, cx: &mut VisualTestContext) -> bool {
    let first = view.read_with(cx, |v, _| v.first_focus());
    cx.update(|window, _| first.is_focused(window))
}

/// Starts signing in and waits for the browser to be sent to the identity server; its link.
fn start(view: &Entity<SignIn>, fake: &Fake, cx: &mut VisualTestContext) -> String {
    view.update_in(cx, |v, window, cx| v.start(Flow::SignIn, window, cx));
    assert_eq!(phase(view, cx), Phase::Waiting);
    run_until(cx, |cx| cx.opened_url().is_some());
    let link = cx.opened_url().unwrap();
    assert!(
        link.starts_with(&format!("{}/authorize?", fake.base)),
        "{link}"
    );
    fake.opened(&link);
    link
}

#[gpui::test]
fn signing_in_through_the_browser_comes_back_with_a_session(cx: &mut TestAppContext) {
    let fake = Fake::start(Exchange::SignedIn);
    let (view, heard, cx) = sign_in_window(&fake.base, cx);
    assert!(keys_at_start(&view, cx), "Sign in has the keys");

    let link = start(&view, &fake, cx);
    assert!(
        keys_at_start(&view, cx),
        "Open the browser again has the keys"
    );
    let browser = support::oidc::come_back(&link);
    run_until(cx, |_| !heard.borrow().is_empty());
    assert_eq!(
        browser.join().unwrap(),
        200,
        "the browser shows the app's page"
    );

    let heard = heard.borrow();
    let [SignInEvent::SignedIn(account)] = heard.as_slice() else {
        panic!("{heard:?}");
    };
    assert_eq!(account.token, TOKEN);
    assert_eq!(account.session_id, "s1");
    assert_eq!(account.device_id, "d1");
    assert_eq!(account.principal.username, "polash");
    assert_eq!(account.principal.display_name, "Polash");
    // The token stays out of what gets logged.
    assert!(!format!("{account:?}").contains(TOKEN));
    assert_eq!(phase(&view, cx), Phase::Ready);
}

#[gpui::test]
fn cancel_stops_waiting_for_the_browser(cx: &mut TestAppContext) {
    let fake = Fake::start(Exchange::SignedIn);
    let (view, heard, cx) = sign_in_window(&fake.base, cx);
    start(&view, &fake, cx);

    view.update_in(cx, |v, window, cx| v.cancel(window, cx));
    assert_eq!(phase(&view, cx), Phase::Cancelled { here: true });
    assert!(keys_at_start(&view, cx), "Sign in has the keys again");
    for _ in 0..5 {
        cx.executor().advance_clock(WORKER_POLL);
        cx.run_until_parked();
    }
    assert!(heard.borrow().is_empty(), "nothing signed in");
    assert_eq!(phase(&view, cx), Phase::Cancelled { here: true });
}

#[gpui::test]
fn esc_cancels_the_wait_then_goes_back(cx: &mut TestAppContext) {
    let fake = Fake::start(Exchange::SignedIn);
    let (view, heard, cx) = sign_in_window(&fake.base, cx);
    start(&view, &fake, cx);

    cx.dispatch_action(Dismiss);
    assert_eq!(phase(&view, cx), Phase::Cancelled { here: true });
    cx.dispatch_action(Dismiss);
    assert!(matches!(heard.borrow().as_slice(), [SignInEvent::Back]));
}

#[gpui::test]
fn a_server_that_is_down_fails_with_retry(cx: &mut TestAppContext) {
    let fake = Fake::start(Exchange::Down);
    let (view, heard, cx) = sign_in_window(&fake.base, cx);
    let link = start(&view, &fake, cx);
    let browser = support::oidc::come_back(&link);
    run_until(cx, |cx| matches!(phase(&view, cx), Phase::Failed(_)));
    let _ = browser.join();

    let Phase::Failed(failure) = phase(&view, cx) else {
        unreachable!()
    };
    assert_eq!(failure.shown, Shown::TryAgain);
    assert!(failure.offers_retry());
    assert!(
        failure.words.starts_with("Couldn't sign you in."),
        "{}",
        failure.words
    );
    assert!(keys_at_start(&view, cx), "Retry has the keys");
    assert!(heard.borrow().is_empty());

    // Retry: the browser opens again.
    view.update_in(cx, |v, window, cx| v.start(Flow::SignIn, window, cx));
    assert_eq!(phase(&view, cx), Phase::Waiting);
}

#[gpui::test]
fn a_sign_in_page_that_isnt_https_never_opens(cx: &mut TestAppContext) {
    // http to somewhere else (`web`'s tests cover file:, smb:, search-ms: and UNC paths).
    let fake =
        Fake::with_sign_in_page(Exchange::SignedIn, Some("http://idm.example.org/authorize"));
    let (view, heard, cx) = sign_in_window(&fake.base, cx);
    view.update_in(cx, |v, window, cx| v.start(Flow::SignIn, window, cx));
    run_until(cx, |cx| matches!(phase(&view, cx), Phase::Failed(_)));
    assert_eq!(cx.opened_url(), None, "nothing opened");
    let Phase::Failed(failure) = phase(&view, cx) else {
        unreachable!()
    };
    assert!(failure.words.starts_with("Couldn't sign you in."));
    assert_eq!(
        failure.shown,
        Shown::NotAllowed,
        "the same page would come again"
    );
    assert!(!failure.offers_retry(), "no Retry");
    assert!(heard.borrow().is_empty());
    // "Open the browser again" has nothing to open either.
    view.update(cx, |v, cx| v.open_again(cx));
    assert_eq!(cx.opened_url(), None);
}

#[test]
fn the_fakes_base64url_is_rfc_4648s() {
    assert_eq!(base64url(b""), "");
    assert_eq!(base64url(b"f"), "Zg");
    assert_eq!(base64url(b"fo"), "Zm8");
    assert_eq!(base64url(b"foo"), "Zm9v");
    assert_eq!(base64url(b"foob"), "Zm9vYg");
    assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
}
