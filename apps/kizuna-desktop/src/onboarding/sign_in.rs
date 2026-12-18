//! Sign in through the system browser (ported from v1, slice 3.1; ADR 027). "Sign in" opens the
//! server's identity server in the browser, where people use their passkey or password;
//! "Create an account" opens the same flow at its sign-up page (`prompt=create`). The app waits
//! on a loopback port (OIDC authorization code with PKCE, RFC 8252: Kizuna never sees a
//! password), then the browser comes back signed in, cancelled or failed.
//!
//! - **Ready:** what will happen, **Sign in** (primary, `external-link`) and **Create an
//!   account**; why the last session ended, when it did.
//! - **Waiting:** "Waiting for your browser…" with the `loader`, **Open the browser again**
//!   (secondary) and **Cancel** (ghost; Esc too).
//! - **Cancelled:** says so in a callout; both ways in again.
//! - **Failed:** the words, as C17 says ([`Failure::of_sign_in`]): Retry where trying again can
//!   work, both ways in again where it can't.
//!
//! The work that blocks (the server's calls, the wait for the browser) runs off the UI thread;
//! the session token is never logged ([`kizuna_session::StoredSession`]'s `Debug` hides it).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Context, EventEmitter, FocusHandle, SharedString, Task, Window};
use kizuna_client_host_native::sign_in::{self, Flow, SignInError};
use kizuna_session::StoredSession;

use crate::failure::Failure;
use crate::web::{self, WebAddress, open_in_browser};
use crate::worker::off_thread;

/// Where the sign-in is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Waiting,
    /// Cancelled here (`here`), or in the browser.
    Cancelled {
        here: bool,
    },
    Failed(Failure),
}

/// What the sign-in tells onboarding.
#[derive(Debug, Clone)]
pub enum SignInEvent {
    /// Signed in: keep this session and go on.
    SignedIn(StoredSession),
    /// Esc while not waiting: back to the servers.
    Back,
    /// "Join with an invite": the join screen (S19).
    Join,
}

/// The sign-in screen for one server.
pub struct SignIn {
    /// The server.
    pub(super) base: String,
    /// This device's id at the server, from an earlier sign-in.
    device_id: Option<String>,
    /// Where its people sign in ("idm-dev.bitbound.app"), once known.
    pub(super) host: Option<SharedString>,
    /// Why the last session ended, until a sign-in starts.
    pub(super) notice: Option<SharedString>,
    /// The workspace an accepted invite waits to join once signed in (S19).
    pub(super) joining: Option<SharedString>,
    pub(super) phase: Phase,
    pub(super) flow: Flow,
    /// The browser's link, once made and checked ("Open the browser again").
    link: Option<WebAddress>,
    /// Stops the wait for the browser.
    cancel: Option<Arc<AtomicBool>>,
    pub(super) focus: Stops,
    _waiting: Option<Task<()>>,
}

/// The screen's Tab stops.
pub(super) struct Stops {
    pub sign_in: FocusHandle,
    pub create: FocusHandle,
    pub again: FocusHandle,
    pub cancel: FocusHandle,
    pub retry: FocusHandle,
    pub join: FocusHandle,
}

impl EventEmitter<SignInEvent> for SignIn {}

impl SignIn {
    /// Signing in to `base` (`host`: where its people sign in, if known), saying `notice`
    /// first (why the last session ended).
    pub fn new(
        base: String,
        host: Option<SharedString>,
        device_id: Option<String>,
        notice: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            base,
            device_id,
            host,
            notice,
            joining: None,
            phase: Phase::Ready,
            flow: Flow::SignIn,
            link: None,
            cancel: None,
            focus: Stops {
                sign_in: stop(cx),
                create: stop(cx),
                again: stop(cx),
                cancel: stop(cx),
                retry: stop(cx),
                join: stop(cx),
            },
            _waiting: None,
        }
    }

    #[must_use]
    pub const fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Why the last session ended, while it shows (until a sign-in starts).
    #[must_use]
    pub const fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
    }

    /// An accepted invite to `workspace` waits for this sign-in: the page says so, through a
    /// cancel or a failure too.
    pub fn set_joining(&mut self, workspace: Option<SharedString>, cx: &mut Context<Self>) {
        self.joining = workspace;
        cx.notify();
    }

    /// The workspace an accepted invite waits to join, while one does.
    #[must_use]
    pub const fn joining(&self) -> Option<&SharedString> {
        self.joining.as_ref()
    }

    /// Where keys go in this phase.
    #[must_use]
    pub fn first_focus(&self) -> FocusHandle {
        match &self.phase {
            Phase::Ready | Phase::Cancelled { .. } => self.focus.sign_in.clone(),
            Phase::Waiting => self.focus.again.clone(),
            // A sign-in's failures never wait (no `SlowDown`): Retry shows at once.
            Phase::Failed(f) if f.offers_retry() => self.focus.retry.clone(),
            Phase::Failed(_) => self.focus.sign_in.clone(),
        }
    }

    /// Where people sign in, as they read it.
    pub(super) fn host_name(&self) -> SharedString {
        self.host
            .clone()
            .unwrap_or_else(|| "your server's sign-in page".into())
    }

    fn set_phase(&mut self, phase: Phase, window: &mut Window, cx: &mut Context<Self>) {
        self.phase = phase;
        window.focus(&self.first_focus(), cx);
        cx.notify();
    }

    /// "Sign in" or "Create an account" (or Retry): opens the browser and waits for it.
    pub fn start(&mut self, flow: Flow, window: &mut Window, cx: &mut Context<Self>) {
        self.stop();
        self.flow = flow;
        self.link = None;
        self.notice = None;
        self.set_phase(Phase::Waiting, window, cx);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        let (base, device) = (self.base.clone(), self.device_id.clone());
        self._waiting = Some(cx.spawn_in(window, async move |this, cx| {
            let started = cx
                .background_executor()
                .spawn(async move { sign_in::start(&base, flow) })
                .await;
            let pending = match started {
                Ok(pending) => pending,
                Err(error) => {
                    let _ = this.update_in(cx, |view, window, cx| {
                        view.answered(Err(error), window, cx);
                    });
                    return;
                }
            };
            let (url, host) = (pending.url().to_owned(), pending.identity_host().to_owned());
            let opened = this.update(cx, |view, cx| {
                view.host = Some(host.into());
                cx.notify();
                // Only a sign-in page at an https address opens (or, in a development build,
                // one on this computer).
                view.link = open_in_browser(&url, Some(&view.base), cx);
                view.link.is_some()
            });
            match opened {
                Ok(true) => {}
                Ok(false) => {
                    let _ = this.update_in(cx, |view, window, cx| view.unsafe_page(window, cx));
                    return;
                }
                Err(_) => return,
            }
            let device = sign_in::this_device(device);
            let answer = off_thread(cx, "kizuna-sign-in", move || {
                pending.finish(&cancel, device)
            })
            .await
            .unwrap_or_else(|| {
                Err(SignInError::Refused(
                    "the sign-in stopped unexpectedly".to_owned(),
                ))
            });
            let _ = this.update_in(cx, |view, window, cx| {
                view.answered(answer.map(stored), window, cx);
            });
        }));
    }

    /// The browser (or the server) answered.
    fn answered(
        &mut self,
        answer: Result<StoredSession, SignInError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.phase != Phase::Waiting {
            return;
        }
        self._waiting = None;
        self.cancel = None;
        match answer {
            Ok(account) => {
                self.set_phase(Phase::Ready, window, cx);
                cx.emit(SignInEvent::SignedIn(account));
            }
            Err(error) => {
                if let SignInError::Unreachable(why) | SignInError::Refused(why) = &error {
                    log::warn!("signing in to {} failed: {why}", self.base);
                }
                let host = self.host_name();
                let phase = match Failure::of_sign_in(&error, self.flow, &host) {
                    Some(failure) => Phase::Failed(failure),
                    None => Phase::Cancelled { here: false },
                };
                self.set_phase(phase, window, cx);
            }
        }
    }

    /// The identity server's sign-in page isn't at a safe address: nothing opened, and trying
    /// again can't change that (C17's `NotAllowed`: no Retry).
    fn unsafe_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phase != Phase::Waiting {
            return;
        }
        self._waiting = None;
        self.cancel = None;
        log::warn!(
            "signing in to {}: its sign-in page isn't at an https address",
            self.base
        );
        self.set_phase(
            Phase::Failed(Failure::of_unsafe_page(self.flow)),
            window,
            cx,
        );
    }

    /// "Cancel" (or Esc) while waiting.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop();
        self.set_phase(Phase::Cancelled { here: true }, window, cx);
    }

    /// "Open the browser again": the same link (made by now, or still on its way).
    pub fn open_again(&self, cx: &mut Context<Self>) {
        if let Some(link) = &self.link {
            web::open(link, cx);
        }
    }

    /// Esc: cancels a wait, or goes back to the servers.
    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phase == Phase::Waiting {
            self.cancel(window, cx);
        } else {
            cx.emit(SignInEvent::Back);
        }
    }

    /// Stops a sign-in waiting for the browser.
    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self._waiting = None;
    }
}

impl Drop for SignIn {
    fn drop(&mut self) {
        // A sign-in still waiting for the browser stops listening.
        self.stop();
    }
}

/// The session the server made, as the keychain keeps it.
fn stored(signed_in: kizuna_client_core::sign_in::SignedIn) -> StoredSession {
    StoredSession {
        token: signed_in.session_token,
        session_id: signed_in.session_id,
        device_id: signed_in.device_id,
        principal: signed_in.principal,
    }
}
