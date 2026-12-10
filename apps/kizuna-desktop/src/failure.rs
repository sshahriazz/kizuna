//! How a failure shows on every screen (C17: `kizuna_client_engine::retry::Shown`). The words
//! are always the failure's own (the server's, safe to show, or the check's); the policy says
//! what kind of no it is, so a screen picks its actions:
//!
//! - `SignIn`: "Sign in", which takes the person to sign in (the session ends, onboarding
//!   opens at signing in);
//! - `TryAgain`: the words, the error id for support, and Retry;
//! - `SlowDown`: the same, Retry only once the server's wait is over (a countdown until then,
//!   counted from when the answer arrived: [`Failure::next_change`] says when to redraw). The
//!   alert says the wait once and that Retry is back once; the ticking seconds sit beside it,
//!   not read out;
//! - `Invalid`: the words beside what was typed (the field's error line), no Retry;
//! - `NotAllowed`, `NotFound`, `Conflict`: the words, no Retry.
//!
//! Signing in through the browser fails in its own ways (`SignInError`); they map onto the
//! same kinds here ([`Failure::of_sign_in`]), so the sign-in screen draws them the same way.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window, div,
};
use kizuna_client_engine::retry::{self, Shown};
use kizuna_client_engine::seconds;
use kizuna_client_host_native::sign_in::{Flow, SignInError};
use kizuna_session::BackendError;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::caption;
use kizuna_ui_kit::traits::{Clickable as _, Sizable as _, Size};

/// A failure as a screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// What kind of no it is.
    pub shown: Shown,
    /// What happened and what to do, in words for people.
    pub words: SharedString,
    /// The server's id for it, for support.
    pub error_id: Option<SharedString>,
    /// When a `SlowDown`'s wait is over, on the executor's clock: when the answer arrived
    /// plus the wait the server named. Retry shows from then.
    pub retry_at: Option<Instant>,
    /// The wait the server named, for a `SlowDown` (what the alert says, once).
    pub wait: Option<Duration>,
}

impl Failure {
    /// How `error` (a command's answer, arrived at `arrived` on the executor's clock) shows.
    #[must_use]
    pub fn of(error: &BackendError, arrived: Instant) -> Self {
        let shown = retry::policy(error).shown;
        let (error_id, wait) = match error {
            BackendError::Api(api) => (api.error_id.clone().map(Into::into), api.retry_after),
            BackendError::Refused(_) | BackendError::NotUnderstood => (None, None),
        };
        let wait = wait.filter(|_| shown == Shown::SlowDown);
        Self {
            shown,
            words: error.message().to_owned().into(),
            error_id,
            retry_at: wait.map(|wait| arrived + wait),
            wait,
        }
    }

    /// A failure in `words`, made here (no server id, no wait).
    #[must_use]
    pub fn said(shown: Shown, words: impl Into<SharedString>) -> Self {
        Self {
            shown,
            words: words.into(),
            error_id: None,
            retry_at: None,
            wait: None,
        }
    }

    /// How a browser sign-in that failed shows (`None`: it was cancelled, which isn't a
    /// failure). `host` is where people sign in ("idm-dev.bitbound.app"). The words are v1's.
    #[must_use]
    pub fn of_sign_in(error: &SignInError, flow: Flow, host: &str) -> Option<Self> {
        let what = match flow {
            Flow::SignIn => "Couldn't sign you in.",
            Flow::CreateAccount => "Couldn't create your account.",
        };
        let (shown, reason, advice) = match error {
            SignInError::Cancelled => return None,
            SignInError::Unreachable(_) => (
                Shown::TryAgain,
                format!("Couldn't reach the identity server at {host}."),
                "Check your connection, then try again. If it keeps happening, the server may \
                 be down: tell your admin.",
            ),
            SignInError::Expired => (
                Shown::TryAgain,
                "The sign-in took too long and expired.".to_owned(),
                "Try again, and finish in your browser within 10 minutes.",
            ),
            SignInError::Disabled => (
                Shown::NotAllowed,
                format!("Your account at {host} is turned off."),
                "A workspace admin can turn it back on.",
            ),
            SignInError::Refused(_) => (
                Shown::TryAgain,
                "The server didn't accept this sign-in.".to_owned(),
                "Try again. If it keeps happening, tell your admin.",
            ),
        };
        Some(Self::said(shown, format!("{what} {reason} {advice}")))
    }

    /// How a sign-in shows whose sign-in page (from the identity server) isn't at a safe
    /// address ([`crate::web`]): nothing opened, and trying again can't help.
    #[must_use]
    pub fn of_unsafe_page(flow: Flow) -> Self {
        let what = match flow {
            Flow::SignIn => "Couldn't sign you in.",
            Flow::CreateAccount => "Couldn't create your account.",
        };
        Self::said(
            Shown::NotAllowed,
            format!(
                "{what} The server's sign-in page isn't at a secure (https) address, so Kizuna \
                 didn't open it. Tell your admin."
            ),
        )
    }

    /// Whether trying again can work: `TryAgain` and `SlowDown` offer Retry.
    #[must_use]
    pub const fn offers_retry(&self) -> bool {
        matches!(self.shown, Shown::TryAgain | Shown::SlowDown)
    }

    /// Whether the person must sign in again: the screen offers "Sign in".
    #[must_use]
    pub fn signs_in(&self) -> bool {
        self.shown == Shown::SignIn
    }

    /// How much of a `SlowDown`'s wait is left at `now` (`None`: none, or it is over).
    #[must_use]
    pub fn left(&self, now: Instant) -> Option<Duration> {
        let left = self.retry_at?.saturating_duration_since(now);
        (!left.is_zero()).then_some(left)
    }

    /// What the alert says at `now`, read out each time it changes: the words, with the whole
    /// wait while it runs and "try again now" once it is over (so twice, never each second).
    #[must_use]
    pub fn line(&self, now: Instant) -> SharedString {
        let Some(wait) = self.wait else {
            return self.words.clone();
        };
        match self.left(now) {
            Some(_) => format!(
                "{} Wait {} s before trying again.",
                self.words,
                seconds(wait)
            ),
            None => format!("{} You can try again now.", self.words),
        }
        .into()
    }

    /// The countdown beside the alert while the wait runs (redrawn each second, not read
    /// out).
    #[must_use]
    pub fn countdown_line(&self, now: Instant) -> Option<SharedString> {
        self.countdown(now)
            .map(|secs| format!("You can try again in {secs} s.").into())
    }

    /// The seconds left before Retry shows, while a `SlowDown`'s wait runs (a second begun
    /// counts).
    #[must_use]
    pub fn countdown(&self, now: Instant) -> Option<u64> {
        self.left(now).map(seconds)
    }

    /// Whether Retry shows at `now`.
    #[must_use]
    pub fn retry_now(&self, now: Instant) -> bool {
        self.offers_retry() && self.left(now).is_none()
    }

    /// When what the line says next changes, while the wait runs: the countdown's next
    /// second, and at the end Retry. A screen showing it redraws then.
    #[must_use]
    pub fn next_change(&self, now: Instant) -> Option<Instant> {
        let (left, retry_at) = (self.left(now)?, self.retry_at?);
        let whole = Duration::from_secs(seconds(left).saturating_sub(1));
        Some(retry_at.checked_sub(whole).unwrap_or(retry_at))
    }
}

/// What Retry (or "Sign in") does.
pub type OnRetry = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a failure's line offers.
#[derive(Default)]
pub struct Actions {
    /// "Try again", when trying again can work (and any wait is over).
    pub retry: Option<OnRetry>,
    /// "Sign in", when the person must sign in again.
    pub sign_in: Option<OnRetry>,
}

/// `failure` as an inline error with element `id`, as it stands now (the executor's clock):
/// its words ([`Failure::line`]), "Try again" when it can work or "Sign in" when it must be
/// done (`focus`: the button's Tab stop), and under it in `caption` the countdown while a
/// `SlowDown`'s wait runs (not read out) and the error id for support.
pub fn inline(
    id: impl Into<ElementId>,
    failure: &Failure,
    focus: &FocusHandle,
    actions: Actions,
    cx: &App,
) -> AnyElement {
    let id = id.into();
    let now = cx.background_executor().now();
    let mut line = inline_error(id.clone(), failure.line(now));
    if let Some(retry) = actions.retry.filter(|_| failure.retry_now(now)) {
        line = line
            .focusable(focus)
            .on_retry(move |event, window, cx| retry(event, window, cx));
    }
    let sign_in = actions.sign_in.filter(|_| failure.signs_in()).map(|go| {
        button((id.clone(), "sign-in"), "Sign in")
            .variant(ButtonStyle::Soft)
            .size(Size::Small)
            .focusable(focus)
            .on_click(move |event, window, cx| go(event, window, cx))
    });
    let countdown = failure
        .countdown_line(now)
        .map(|text| caption(text).readable((id.clone(), "countdown")));
    let error_id = failure
        .error_id
        .clone()
        .filter(|_| failure.offers_retry())
        .map(|error_id| caption(format!("Error ID: {error_id}")).readable((id, "error-id")));
    let space = &cx.theme().space;
    // "Sign in" sits beside the words, as "Try again" does in the kit's inline error.
    let first = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space.s3)
        .child(line)
        .children(sign_in);
    div()
        .flex()
        .flex_col()
        .gap(space.s1)
        .child(first)
        .children(countdown)
        .children(error_id)
        .into_any_element()
}

#[cfg(test)]
mod tests;
