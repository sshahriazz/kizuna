//! The policy's table, row by row.

use kizuna_client_core::backend::{ApiError, CANT_DO_YET, Command, MessagingCommand};

use super::*;

fn api(code: ErrorCode) -> BackendError {
    ApiError::new(code, "no").into()
}

const ALL: [Kind; 5] = [
    Kind::Keyed,
    Kind::ReadOnly,
    Kind::LatestWins,
    Kind::SetState,
    Kind::NotRetried,
];

/// Every code the contract names has its row (by wire name, so a code the
/// server adds shows up here first).
#[test]
fn every_code_has_a_row() {
    let rows: Vec<(&str, Again, Shown)> = (1..=8)
        .map(|raw| {
            let code = ErrorCode::try_from(raw).unwrap();
            let p = policy(&api(code));
            (code.as_str_name(), p.again, p.shown)
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("ERROR_CODE_UNAUTHENTICATED", Again::Never, Shown::SignIn),
            ("ERROR_CODE_FORBIDDEN", Again::Never, Shown::NotAllowed),
            ("ERROR_CODE_NOT_FOUND", Again::Never, Shown::NotFound),
            ("ERROR_CODE_INVALID", Again::Never, Shown::Invalid),
            ("ERROR_CODE_CONFLICT", Again::Never, Shown::Conflict),
            ("ERROR_CODE_RATE_LIMITED", Again::Retryable, Shown::SlowDown),
            ("ERROR_CODE_UNAVAILABLE", Again::Retryable, Shown::TryAgain),
            ("ERROR_CODE_INTERNAL", Again::SafeToRepeat, Shown::TryAgain),
        ]
    );
    assert!(ErrorCode::try_from(9).is_err(), "a new code needs its row");
}

#[test]
fn which_kinds_go_again() {
    let allowed =
        |again: Again| -> Vec<Kind> { ALL.into_iter().filter(|k| again.allows(*k)).collect() };
    assert_eq!(allowed(Again::Never), []);
    assert_eq!(
        allowed(Again::Retryable),
        [
            Kind::Keyed,
            Kind::ReadOnly,
            Kind::LatestWins,
            Kind::SetState
        ]
    );
    assert_eq!(
        allowed(Again::SafeToRepeat),
        [Kind::Keyed, Kind::ReadOnly, Kind::SetState]
    );
    let internal = api(ErrorCode::Internal);
    assert!(wait(&internal, Kind::LatestWins, 1, Duration::ZERO).is_none());
    assert!(wait(&internal, Kind::Keyed, 1, Duration::ZERO).is_some());
    assert!(wait(&internal, Kind::SetState, 1, Duration::ZERO).is_some());
    for kind in ALL {
        assert_eq!(
            wait(&api(ErrorCode::Unavailable), kind, 1, Duration::ZERO).is_some(),
            kind != Kind::NotRetried,
            "{kind:?}"
        );
    }
}

#[test]
fn unknown_codes_and_none_show_try_again_and_are_not_retried() {
    for raw in [0, 9, 42, -1] {
        let e: BackendError = ApiError::new(ServerCode::from_wire(raw), "new").into();
        assert_eq!(policy(&e), Policy::once(Shown::TryAgain), "{raw}");
        assert_eq!(wait(&e, Kind::ReadOnly, 1, Duration::ZERO), None);
    }
}

#[test]
fn checks_made_here_and_unread_answers_are_never_retried() {
    let rows = [
        (Refusal::Invalid("x".into()).into(), Shown::Invalid),
        (Refusal::Forbidden("x".into()).into(), Shown::NotAllowed),
        (Refusal::NotSignedIn.into(), Shown::SignIn),
        (Refusal::NotConnected.into(), Shown::TryAgain),
        (Refusal::NotResent.into(), Shown::TryAgain),
        (BackendError::NotUnderstood, Shown::TryAgain),
    ];
    for (e, shown) in rows {
        assert_eq!(policy(&e), Policy::once(shown), "{e:?}");
        assert_eq!(wait(&e, Kind::ReadOnly, 1, Duration::ZERO), None);
    }
}

/// An older server says so to a command it doesn't have, every time.
#[test]
fn a_command_the_server_lacks_is_never_retried() {
    let old = ApiError::new(ErrorCode::Unavailable, CANT_DO_YET).into();
    assert_eq!(policy(&old), Policy::once(Shown::TryAgain));
    assert_eq!(wait(&old, Kind::ReadOnly, 1, Duration::ZERO), None);
}

#[test]
fn unavailable_backs_off_then_stops() {
    let down = api(ErrorCode::Unavailable);
    let waits: Vec<_> = (0..=RETRIES + 1)
        .map(|n| wait(&down, Kind::ReadOnly, n, Duration::ZERO))
        .collect();
    assert_eq!(
        waits,
        [
            None,
            Some(Duration::from_secs(1)),
            Some(Duration::from_secs(2)),
            Some(Duration::from_secs(4)),
            None,
        ]
    );
    assert_eq!(backoff(40), HOLD_MAX, "capped");
}

/// A wait the server names is believed and doesn't count against
/// [`RETRIES`]; the cap is the time since the first failure.
#[test]
fn the_server_s_wait_is_believed_until_the_hold_runs_out() {
    let slow = |ms| -> BackendError {
        ApiError::new(ErrorCode::RateLimited, "Slow down")
            .with_retry_after(Duration::from_millis(ms))
            .into()
    };
    let at = Duration::from_secs;
    assert_eq!(
        wait(&slow(1_500), Kind::Keyed, 0, at(0)),
        Some(Duration::from_millis(1_500))
    );
    assert_eq!(
        wait(&slow(1_500), Kind::Keyed, 0, at(20)),
        Some(Duration::from_millis(1_500)),
        "not counted: any number of times"
    );
    assert_eq!(
        wait(&slow(1_500), Kind::Keyed, 0, at(29)),
        None,
        "past the hold"
    );
    assert_eq!(wait(&slow(30_000), Kind::Keyed, 0, at(0)), Some(HOLD_MAX));
    assert_eq!(
        wait(&slow(30_001), Kind::Keyed, 0, at(0)),
        None,
        "too long: shown"
    );
    // None named: the backoff, counted.
    assert_eq!(
        wait(&api(ErrorCode::RateLimited), Kind::Keyed, 2, at(0)),
        Some(Duration::from_secs(2))
    );
    // A wait named with a code that isn't retried changes nothing.
    let taken: BackendError = ApiError::new(ErrorCode::Conflict, "taken")
        .with_retry_after(Duration::from_secs(1))
        .into();
    assert_eq!(wait(&taken, Kind::Keyed, 0, at(0)), None);
}

/// A wait the server names with `UNAVAILABLE` or `INTERNAL` is at least
/// [`BACKOFF_BASE`]: a named 1 ms goes again once a second, so at most
/// 31 times in [`HOLD_MAX`]. `RATE_LIMITED`'s is as named (its queue
/// paces it).
#[test]
fn a_named_wait_is_at_least_the_backoff_base() {
    let down: BackendError = ApiError::new(ErrorCode::Unavailable, "restarting")
        .with_retry_after(Duration::from_millis(1))
        .into();
    assert_eq!(
        wait(&down, Kind::Keyed, 0, Duration::ZERO),
        Some(BACKOFF_BASE)
    );
    let (mut since, mut tries) = (Duration::ZERO, 1);
    while let Some(next) = wait(&down, Kind::Keyed, 0, since) {
        since += next;
        tries += 1;
    }
    assert_eq!((tries, since), (31, HOLD_MAX));
    let internal: BackendError = ApiError::new(ErrorCode::Internal, "oops")
        .with_retry_after(Duration::from_millis(1))
        .into();
    assert_eq!(
        wait(&internal, Kind::Keyed, 0, Duration::ZERO),
        Some(BACKOFF_BASE)
    );
    let slow: BackendError = ApiError::new(ErrorCode::RateLimited, "Slow down")
        .with_retry_after(Duration::from_millis(200))
        .into();
    assert_eq!(
        wait(&slow, Kind::Keyed, 0, Duration::ZERO),
        Some(Duration::from_millis(200))
    );
}

/// A channel's slow mode (10.4) names when the channel takes the send:
/// believed however long, past [`HOLD_MAX`]; only for kinds that go again.
#[test]
fn slow_mode_s_wait_is_believed_however_long() {
    let slowed: BackendError = ApiError::new(
        ErrorCode::RateLimited,
        kizuna_client_core::backend::messaging::limits::SLOWED,
    )
    .with_retry_after(Duration::from_secs(600))
    .into();
    assert!(slowed.is_slowed() && slowed.is_rate_limited());
    assert_eq!(
        wait(&slowed, Kind::Keyed, 0, Duration::from_secs(29)),
        Some(Duration::from_secs(600))
    );
    assert_eq!(wait(&slowed, Kind::NotRetried, 0, Duration::ZERO), None);
    let elsewhere: BackendError = ApiError::new(ErrorCode::RateLimited, "Slow down")
        .with_retry_after(Duration::from_secs(600))
        .into();
    assert!(!elsewhere.is_slowed());
    assert_eq!(wait(&elsewhere, Kind::Keyed, 0, Duration::ZERO), None);
}

/// D11: an unanswered command goes again on a new connection unless the
/// server may have run it already and wouldn't know.
#[test]
fn only_commands_safe_to_repeat_go_again_after_a_drop() {
    use crate::requests;
    let general = kizuna_client_core::backend::Id::from_u128(2);
    let m = kizuna_client_core::backend::Id::from_u128(3);
    assert!(sent_again_after_a_drop(&requests::react(
        general,
        m,
        "👍".into(),
        true
    )));
    assert!(sent_again_after_a_drop(&requests::my_workspaces()));
    let mute = requests::access::mute_member(
        general,
        kizuna_client_core::backend::Id::from_u128(4),
        kizuna_client_core::backend::MuteFor::Hour,
        String::new(),
    );
    assert!(!sent_again_after_a_drop(&mute));
}

/// A forum's whole list of tags is made from what they were: it neither
/// waits for a connection nor goes again on the next.
#[test]
fn a_forums_tags_never_wait_for_a_connection() {
    use crate::requests;
    let forum = kizuna_client_core::backend::Id::from_u128(2);
    let set = requests::set_forum_tags(forum, Vec::new());
    assert!(!waits_for_a_connection(&set));
    assert!(!sent_again_after_a_drop(&set));
    assert!(waits_for_a_connection(&requests::my_workspaces()));
}

/// A draft's change, an emptying too, would go over words written on
/// another device meanwhile: the composer asks what is there first.
#[test]
fn a_drafts_change_goes_only_on_the_connection_it_was_made_on() {
    for clear in [true, false] {
        let change = kizuna_client_core::backend::DraftChange {
            channel: kizuna_client_core::backend::Id::from_u128(2),
            update: Vec::new(),
            replaces_seq: 0,
            clear,
        };
        let change = Command::Messaging(MessagingCommand::UpdateDraft(change));
        assert!(!waits_for_a_connection(&change));
        assert!(!sent_again_after_a_drop(&change));
        assert_eq!(crate::kinds::kind(&change) == Kind::SetState, clear);
    }
}
