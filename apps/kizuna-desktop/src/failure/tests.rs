use std::time::{Duration, Instant};

use kizuna_client_engine::retry::Shown;
use kizuna_client_host_native::sign_in::{Flow, SignInError};
use kizuna_session::{ApiError, BackendError, ErrorCode, Refusal};

use super::Failure;

fn api(code: ErrorCode) -> BackendError {
    BackendError::Api(ApiError {
        error_id: Some("err-7".into()),
        ..ApiError::new(code, "Couldn't save that.")
    })
}

#[test]
fn every_kind_of_no_shows_its_own_way() {
    let cases = [
        (ErrorCode::Unavailable, Shown::TryAgain, true),
        (ErrorCode::Internal, Shown::TryAgain, true),
        (ErrorCode::RateLimited, Shown::SlowDown, true),
        (ErrorCode::Unauthenticated, Shown::SignIn, false),
        (ErrorCode::Forbidden, Shown::NotAllowed, false),
        (ErrorCode::NotFound, Shown::NotFound, false),
        (ErrorCode::Invalid, Shown::Invalid, false),
        (ErrorCode::Conflict, Shown::Conflict, false),
    ];
    let t0 = Instant::now();
    for (code, shown, retry) in cases {
        let failure = Failure::of(&api(code), t0);
        assert_eq!(failure.shown, shown, "{code:?}");
        assert_eq!(
            failure.offers_retry(),
            retry,
            "{code:?}: Retry only when it can work"
        );
        assert_eq!(
            failure.words.as_ref(),
            "Couldn't save that.",
            "the failure's own words"
        );
        assert_eq!(failure.error_id.as_deref(), Some("err-7"));
    }
    assert!(Failure::of(&api(ErrorCode::Unauthenticated), t0).signs_in());
    assert!(!Failure::of(&api(ErrorCode::Forbidden), t0).signs_in());
}

#[test]
fn refusals_made_here_show_as_the_policy_says() {
    let t0 = Instant::now();
    let not_connected = Failure::of(&BackendError::Refused(Refusal::NotConnected), t0);
    assert_eq!(not_connected.shown, Shown::TryAgain);
    assert_eq!(not_connected.error_id, None, "nothing reached the server");
    let invalid = Failure::of(
        &BackendError::Refused(Refusal::Invalid("Too long.".into())),
        t0,
    );
    assert_eq!(invalid.shown, Shown::Invalid);
    assert!(!invalid.offers_retry());
    assert_eq!(invalid.words.as_ref(), "Too long.");
    let signed_out = Failure::of(&BackendError::Refused(Refusal::NotSignedIn), t0);
    assert!(signed_out.signs_in());
    let unread = Failure::of(&BackendError::NotUnderstood, t0);
    assert!(unread.offers_retry());
}

#[test]
fn slow_down_counts_down_from_when_it_arrived_before_retry_shows() {
    let t0 = Instant::now();
    let ms = Duration::from_millis;
    let mut error = ApiError::new(ErrorCode::RateLimited, "You're going too fast.");
    error.retry_after = Some(Duration::from_secs(12));
    let failure = Failure::of(&BackendError::Api(error), t0);
    assert_eq!(failure.retry_at, Some(t0 + Duration::from_secs(12)));
    let waiting = "You're going too fast. Wait 12 s before trying again.";
    assert_eq!(
        failure.line(t0).as_ref(),
        waiting,
        "the alert says the wait once"
    );

    let at = t0 + ms(800);
    assert_eq!(failure.left(at), Some(ms(11_200)));
    assert_eq!(failure.countdown(at), Some(12), "a second begun counts");
    assert!(!failure.retry_now(at), "no Retry while the wait runs");
    assert_eq!(
        failure.countdown_line(at).as_deref(),
        Some("You can try again in 12 s.")
    );
    assert_eq!(
        failure.next_change(at),
        Some(t0 + Duration::from_secs(1)),
        "when it reads 11 s"
    );
    let last = t0 + ms(11_500);
    assert_eq!(failure.countdown(last), Some(1));
    assert_eq!(
        failure.line(last).as_ref(),
        waiting,
        "the alert doesn't tick (it would be read out every second)"
    );
    assert_eq!(
        failure.next_change(last),
        Some(t0 + Duration::from_secs(12)),
        "Retry"
    );

    let over = t0 + Duration::from_secs(12);
    assert!(failure.retry_now(over), "Retry once it is over");
    assert_eq!(
        failure.line(over).as_ref(),
        "You're going too fast. You can try again now.",
        "and says once that Retry is back"
    );
    assert_eq!(failure.countdown_line(over), None);
    assert_eq!(failure.next_change(over), None, "nothing more to redraw");

    // Only a slow-down waits; one without a named wait offers Retry at once.
    let busy = Failure::of(&api(ErrorCode::Unavailable), t0);
    assert_eq!((busy.retry_at, busy.countdown(at)), (None, None));
    assert_eq!(
        busy.line(at).as_ref(),
        "Couldn't save that.",
        "just the words"
    );
    assert!(busy.retry_now(at));
    let unnamed = Failure::of(&api(ErrorCode::RateLimited), t0);
    assert!(unnamed.retry_now(t0));
}

#[test]
fn a_browser_sign_in_fails_in_words_with_retry_where_it_can_work() {
    let host = "idm-dev.bitbound.app";
    assert_eq!(
        Failure::of_sign_in(&SignInError::Cancelled, Flow::SignIn, host),
        None,
        "cancelled isn't a failure"
    );
    let unreachable = Failure::of_sign_in(
        &SignInError::Unreachable("refused".into()),
        Flow::SignIn,
        host,
    )
    .expect("a failure");
    assert_eq!(unreachable.shown, Shown::TryAgain);
    assert!(
        unreachable
            .words
            .starts_with("Couldn't sign you in. Couldn't reach")
    );
    assert!(unreachable.words.contains(host));
    assert!(
        !unreachable.words.contains("refused"),
        "details go to the log, not the screen"
    );
    let expired =
        Failure::of_sign_in(&SignInError::Expired, Flow::CreateAccount, host).expect("a failure");
    assert!(expired.words.starts_with("Couldn't create your account."));
    assert!(expired.offers_retry());
    let disabled =
        Failure::of_sign_in(&SignInError::Disabled, Flow::SignIn, host).expect("a failure");
    assert_eq!(disabled.shown, Shown::NotAllowed);
    assert!(
        !disabled.offers_retry(),
        "trying again can't turn an account back on"
    );
    let refused = Failure::of_sign_in(&SignInError::Refused("bad".into()), Flow::SignIn, host)
        .expect("a failure");
    assert!(refused.offers_retry());
}

#[test]
fn an_unsafe_sign_in_page_is_not_allowed_without_retry() {
    for (flow, what) in [
        (Flow::SignIn, "Couldn't sign you in."),
        (Flow::CreateAccount, "Couldn't create your account."),
    ] {
        let failure = Failure::of_unsafe_page(flow);
        assert_eq!(failure.shown, Shown::NotAllowed);
        assert!(!failure.offers_retry(), "trying again opens the same page");
        assert!(failure.words.starts_with(what));
        assert!(failure.words.contains("https"));
    }
}
