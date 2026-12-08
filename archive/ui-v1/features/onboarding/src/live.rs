//! Onboarding against a real server (slice 3.1): used when the app's
//! session is live ([`kizuna_session::Session::is_live`]); otherwise the
//! screens run on the mock.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{App, AsyncApp, Entity};
use kizuna_client_core::health::{ServerStatus, fetch_status};
use kizuna_client_core::sign_in::{self, SignInError};
use kizuna_session::Session;

use crate::sign_in::{BrowserFlow, Failure};

/// How long a server check waits.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// How often a wait on a worker thread looks for its answer.
const POLL: Duration = Duration::from_millis(200);

/// The live session and its server, when there is one.
pub(crate) fn session(cx: &App) -> Option<(Entity<Session>, String)> {
    let session = kizuna_session::session(cx)?;
    let base = {
        let s = session.read(cx);
        if !s.is_live() {
            return None;
        }
        s.base_url()?.to_owned()
    };
    Some((session, base))
}

/// How fast `base` answers, in milliseconds; `None`: it doesn't (blocking).
pub(crate) fn round_trip_ms(base: &str) -> Option<u32> {
    let started = Instant::now();
    match fetch_status(base, CHECK_TIMEOUT).0 {
        ServerStatus::Reachable(_) => {
            Some(u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX))
        }
        ServerStatus::Unknown | ServerStatus::Unreachable(_) => None,
    }
}

/// Where `base`'s people sign in ("idm-dev.bitbound.app"; blocking).
pub(crate) fn identity_host(base: &str) -> Option<String> {
    sign_in::sign_in_config(base)
        .ok()
        .map(|config| sign_in::host_of(&config.issuer))
}

pub(crate) fn flow(flow: BrowserFlow) -> sign_in::Flow {
    match flow {
        BrowserFlow::SignIn => sign_in::Flow::SignIn,
        BrowserFlow::CreateAccount => sign_in::Flow::CreateAccount,
    }
}

/// A failed sign-in as the screen shows it, with the details for "Copy
/// details" (`None`: cancelled).
pub(crate) fn failure(error: SignInError) -> Option<(Failure, Option<String>)> {
    match error {
        SignInError::Cancelled => None,
        SignInError::Expired => Some((Failure::Expired, None)),
        SignInError::Disabled => Some((Failure::Disabled, None)),
        SignInError::Unreachable(why) => Some((Failure::Unreachable, Some(why))),
        SignInError::Refused(why) => Some((Failure::Refused, Some(why))),
    }
}

/// Runs `work` (which may block for minutes) on its own thread and waits
/// for it without holding an executor thread. `None`: it panicked.
pub(crate) async fn off_thread<T: Send + 'static>(
    cx: &mut AsyncApp,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    std::thread::Builder::new()
        .name("kizuna-sign-in".into())
        .spawn(move || {
            let answer = work();
            if let Ok(mut slot) = out.lock() {
                *slot = Some(answer);
            }
        })
        .ok()?;
    loop {
        let finished = Arc::strong_count(&slot) == 1;
        if let Some(answer) = slot.lock().ok()?.take() {
            return Some(answer);
        }
        if finished {
            return None;
        }
        cx.background_executor().timer(POLL).await;
    }
}
