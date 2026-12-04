//! Sign in (slice 3.1, mock): "Sign in" opens the server's identity server
//! (ZITADEL, ADR 027) in the system browser, where people use their passkey
//! or password; "Create an account" opens the same flow at its sign-up page
//! (open sign-up: OIDC `prompt=create`), where they make the account and its
//! passkey or password. Either way the app waits, then the browser comes back
//! signed in, cancelled or failed (OIDC authorization code with PKCE and a
//! loopback redirect, RFC 8252: Kizuna never sees a password).
//!
//! - **Ready:** the server, what will happen, **Sign in** and **Create an
//!   account**; a link to join with an invite.
//! - **Waiting:** "Finish signing in in your browser" (or "creating your
//!   account"), the identity host and a progress indicator; **Open browser
//!   again**, **Copy link**, **Cancel** (or Esc).
//! - **Cancelled:** says so, and both ways in again.
//! - **Failed:** the reason in plain words, **Try again** and **Copy
//!   details** for whoever helps.
//! - **Signed in:** on to the first run, or, when it started from an invite
//!   ([`crate::join`]), straight into that workspace.
//!
//! Mock: no browser opens. What it "does" is the Developer menu's pick
//! ([`set_sign_in_outcome`]): it answers after [`BROWSER_ROUND_TRIP`].

use std::time::Duration;

use gpui::{
    App, Context, FocusHandle, Global, IntoElement, ParentElement, SharedString, Styled, Window,
    div, px,
};
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::frame;
use kizuna_ui_kit::status::spinner;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, card, form, media, text, toolbar};

use crate::{Onboarding, OnboardingEvent, Step, link_row};

/// How long the mock browser takes to answer.
pub const BROWSER_ROUND_TRIP: Duration = Duration::from_millis(1500);

/// What the browser is opened for: the same OIDC flow, at the sign-in or the
/// sign-up page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrowserFlow {
    #[default]
    SignIn,
    /// Open sign-up (`prompt=create`): a new account, then signed in.
    CreateAccount,
}

/// Why signing in failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The identity server didn't answer.
    Unreachable,
    /// The sign-in took too long, and its code expired.
    Expired,
    /// The account exists but is turned off.
    Disabled,
}

impl Failure {
    /// What happened, in plain words.
    #[must_use]
    pub fn reason(self, identity: &str) -> String {
        match self {
            Self::Unreachable => format!("Couldn't reach the identity server at {identity}."),
            Self::Expired => "The sign-in took too long and expired.".into(),
            Self::Disabled => format!("Your account at {identity} is turned off."),
        }
    }

    /// What to do about it.
    #[must_use]
    pub fn advice(self) -> &'static str {
        match self {
            Self::Unreachable => {
                "Check your connection, then try again. If it keeps happening, the server may be down: copy the details for your admin."
            }
            Self::Expired => "Try again, and finish in your browser within 10 minutes.",
            Self::Disabled => {
                "A workspace admin can turn it back on. Copy the details and send them to one."
            }
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Unreachable => "identity_unreachable",
            Self::Expired => "authorization_expired",
            Self::Disabled => "account_disabled",
        }
    }
}

/// What the mock browser does after "Sign in" (Developer → Sign-in outcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SignInOutcome {
    /// Signed in, after [`BROWSER_ROUND_TRIP`].
    #[default]
    Succeed,
    /// The person cancelled in the browser.
    Cancel,
    /// It failed, for this reason.
    Fail(Failure),
    /// The browser never comes back: the screen keeps waiting.
    NeverReturns,
}

impl SignInOutcome {
    pub const ALL: [Self; 6] = [
        Self::Succeed,
        Self::Cancel,
        Self::Fail(Failure::Unreachable),
        Self::Fail(Failure::Expired),
        Self::Fail(Failure::Disabled),
        Self::NeverReturns,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Succeed => "Succeeds (after 1.5 s)",
            Self::Cancel => "Cancelled in the browser",
            Self::Fail(Failure::Unreachable) => "Fails: can't reach the identity server",
            Self::Fail(Failure::Expired) => "Fails: the sign-in expired",
            Self::Fail(Failure::Disabled) => "Fails: the account is turned off",
            Self::NeverReturns => "Never returns (keeps waiting)",
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Succeed => "succeed",
            Self::Cancel => "cancel",
            Self::Fail(Failure::Unreachable) => "fail-unreachable",
            Self::Fail(Failure::Expired) => "fail-expired",
            Self::Fail(Failure::Disabled) => "fail-disabled",
            Self::NeverReturns => "never-returns",
        }
    }
}

struct Outcome(SignInOutcome);

impl Global for Outcome {}

/// What the mock browser does on the next sign-in (Developer menu; tests).
pub fn set_sign_in_outcome(outcome: SignInOutcome, cx: &mut App) {
    cx.set_global(Outcome(outcome));
    // The sign-in screen's hint says which.
    cx.refresh_windows();
}

/// What the mock browser does on the next sign-in.
#[must_use]
pub fn sign_in_outcome(cx: &App) -> SignInOutcome {
    cx.try_global::<Outcome>().map(|o| o.0).unwrap_or_default()
}

/// Where signing in is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInPhase {
    /// Not started.
    Ready,
    /// The browser is out; waiting for it.
    Waiting,
    /// Cancelled: here (`here`), or in the browser.
    Cancelled {
        here: bool,
    },
    Failed(Failure),
}

impl Onboarding {
    #[must_use]
    pub fn sign_in_phase(&self) -> SignInPhase {
        self.sign_in
    }

    /// What the browser was (or will be) opened for.
    #[must_use]
    pub fn browser_flow(&self) -> BrowserFlow {
        self.flow
    }

    /// The link the browser opens (mock: the shape of an OIDC authorisation
    /// URL with PKCE; nothing answers there).
    fn sign_in_link(&self) -> String {
        let create = match self.flow {
            BrowserFlow::SignIn => "",
            BrowserFlow::CreateAccount => "&prompt=create",
        };
        format!(
            "https://{}/oauth/v2/authorize?client_id=kizuna-desktop&response_type=code&scope=openid%20profile%20email&code_challenge_method=S256&redirect_uri=http%3A%2F%2F127.0.0.1%3A49152%2Fcallback{create}",
            self.current_server().identity
        )
    }

    pub(crate) fn sign_in_first_control(&self) -> FocusHandle {
        match self.sign_in {
            SignInPhase::Ready | SignInPhase::Cancelled { .. } => self.sign_in_button.clone(),
            SignInPhase::Waiting => self.open_again.clone(),
            SignInPhase::Failed(_) => self.try_again.clone(),
        }
    }

    fn set_phase(&mut self, phase: SignInPhase, cx: &mut Context<Self>) {
        self.sign_in = phase;
        self.enter = true;
        self.copied = None;
        cx.notify();
    }

    /// "Sign in": opens the browser (mock: doesn't) and waits for it.
    pub fn start_sign_in(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.open_browser(BrowserFlow::SignIn, cx);
    }

    /// "Create an account": the browser at the sign-up page; waits for it.
    pub fn start_create_account(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.open_browser(BrowserFlow::CreateAccount, cx);
    }

    pub(crate) fn open_browser(&mut self, flow: BrowserFlow, cx: &mut Context<Self>) {
        let identity = self.current_server().identity.clone();
        self.flow = flow;
        self.set_phase(SignInPhase::Waiting, cx);
        self.announce(
            match flow {
                BrowserFlow::SignIn => {
                    format!("Opened {identity} in your browser. Finish signing in there.")
                }
                BrowserFlow::CreateAccount => {
                    format!("Opened {identity} in your browser. Create your account there.")
                }
            },
            false,
        );
        let outcome = sign_in_outcome(cx);
        self._waiting = (outcome != SignInOutcome::NeverReturns).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(BROWSER_ROUND_TRIP).await;
                this.update(cx, |view, cx| view.browser_answered(outcome, cx))
                    .ok();
            })
        });
    }

    /// The browser came back with `outcome`.
    fn browser_answered(&mut self, outcome: SignInOutcome, cx: &mut Context<Self>) {
        if self.step != Step::SignIn || self.sign_in != SignInPhase::Waiting {
            return;
        }
        self._waiting = None;
        let identity = self.current_server().identity.clone();
        match outcome {
            SignInOutcome::NeverReturns => {}
            SignInOutcome::Succeed => {
                let done = match self.flow {
                    BrowserFlow::SignIn => "Signed in.",
                    BrowserFlow::CreateAccount => "Account created. Signed in.",
                };
                if let Some(invite) = self.pending_invite.take() {
                    // Signed in: now the invite is accepted (live:
                    // directory.accept_invite) and its workspace opens.
                    self.announce(format!("{done} Joined {}.", invite.workspace), false);
                    cx.emit(OnboardingEvent::Done {
                        workspace: invite.workspace.into(),
                    });
                } else {
                    self.announce(done, false);
                    self.set_step(Step::FirstRun, cx);
                }
            }
            SignInOutcome::Cancel => {
                self.announce(
                    match self.flow {
                        BrowserFlow::SignIn => "Sign-in cancelled in your browser.",
                        BrowserFlow::CreateAccount => "Sign-up cancelled in your browser.",
                    },
                    false,
                );
                self.set_phase(SignInPhase::Cancelled { here: false }, cx);
            }
            SignInOutcome::Fail(failure) => {
                let what = match self.flow {
                    BrowserFlow::SignIn => "Couldn't sign in.",
                    BrowserFlow::CreateAccount => "Couldn't create your account.",
                };
                self.announce(format!("{what} {}", failure.reason(&identity)), true);
                self.set_phase(SignInPhase::Failed(failure), cx);
            }
        }
    }

    /// "Cancel" (or Esc) while waiting.
    pub fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        self._waiting = None;
        self.announce(
            match self.flow {
                BrowserFlow::SignIn => "Sign-in cancelled.",
                BrowserFlow::CreateAccount => "Sign-up cancelled.",
            },
            false,
        );
        self.set_phase(SignInPhase::Cancelled { here: true }, cx);
    }

    fn open_browser_again(&mut self, cx: &mut Context<Self>) {
        let identity = self.current_server().identity.clone();
        self.announce(format!("Opened {identity} in your browser again."), false);
        cx.notify();
    }

    fn copy_sign_in_link(&mut self, cx: &mut Context<Self>) {
        self.announce("Link copied. Paste it into your browser.", false);
        self.copy("copy-sign-in-link", self.sign_in_link(), cx);
    }

    fn copy_failure_details(&mut self, failure: Failure, cx: &mut Context<Self>) {
        let server = self.current_server();
        let what = match self.flow {
            BrowserFlow::SignIn => "sign in",
            BrowserFlow::CreateAccount => "create an account",
        };
        let details = format!(
            "Kizuna couldn't {what}.\nReason: {} ({})\nServer: {}\nIdentity server: {}",
            failure.reason(&server.identity),
            failure.code(),
            server.url,
            server.identity
        );
        self.announce("Details copied.", false);
        self.copy("copy-details", details, cx);
    }

    pub(crate) fn sign_in_titles(&self) -> (SharedString, SharedString) {
        let identity = &self.current_server().identity;
        let create = self.flow == BrowserFlow::CreateAccount;
        let (title, subtitle) = match self.sign_in {
            SignInPhase::Ready => (
                "Sign in",
                "In your browser, with your passkey or password.".to_owned(),
            ),
            SignInPhase::Waiting if create => (
                "Finish creating your account in your browser",
                format!("Waiting for {identity}…"),
            ),
            SignInPhase::Waiting => (
                "Finish signing in in your browser",
                format!("Waiting for {identity}…"),
            ),
            SignInPhase::Cancelled { .. } if create => (
                "Sign-up cancelled",
                "Nothing changed. Sign in or create an account when you're ready.".to_owned(),
            ),
            SignInPhase::Cancelled { .. } => (
                "Sign-in cancelled",
                "Nothing changed. Sign in or create an account when you're ready.".to_owned(),
            ),
            SignInPhase::Failed(_) if create => (
                "Couldn't create your account",
                "Nothing changed on this device.".to_owned(),
            ),
            SignInPhase::Failed(_) => (
                "Couldn't sign you in",
                "Nothing changed on this device.".to_owned(),
            ),
        };
        (title.into(), subtitle.into())
    }

    pub(crate) fn sign_in_screen(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let server = self.current_server().clone();
        let identity = server.identity.clone();
        let create = self.flow == BrowserFlow::CreateAccount;
        let body = div().flex().flex_col().gap(px(space::S4));
        // Both ways in: the same browser flow, at the sign-in or sign-up page.
        let start_buttons = |this: &Self, cx: &mut Context<Self>| {
            toolbar::actions()
                .justify_start()
                .child(
                    button(
                        "sign-in",
                        "Sign in",
                        ButtonStyle::Primary,
                        &this.sign_in_button,
                        theme,
                    )
                    .leading_icon(Icon::ExternalLink)
                    .on_click(cx.listener(|view, _, window, cx| view.start_sign_in(window, cx))),
                )
                .child(
                    button(
                        "create-account",
                        "Create an account",
                        ButtonStyle::Secondary,
                        &this.create_account,
                        theme,
                    )
                    .leading_icon(Icon::ExternalLink)
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.start_create_account(window, cx);
                    })),
                )
        };
        // Started from an invite: where signing in leads.
        let joining = self.pending_invite.map(|invite| {
            text::readable(
                "joining-after",
                format!("Then you'll join {}.", invite.workspace),
                text::secondary,
                theme,
            )
        });
        let body = match self.sign_in {
            SignInPhase::Ready => body
                .child(
                    card::well(theme)
                        .flex_row()
                        .items_center()
                        .gap(px(space::S3))
                        .child(kizuna_ui_kit::icon::icon(
                            Icon::Monitor,
                            theme.colors.text_secondary,
                        ))
                        .child(text::two_lines(
                            server.name.clone(),
                            server.url.clone(),
                            theme,
                        )),
                )
                .child(text::readable(
                    "sign-in-about",
                    format!(
                        "You'll sign in at {identity} in your browser, with your passkey or password. New here? Create an account there; Kizuna never sees your password."
                    ),
                    text::secondary,
                    theme,
                ))
                .child(start_buttons(self, cx))
                .child(form::hint(
                    "mock-hint",
                    format!(
                        "Mock: no browser opens. Developer → Sign-in outcome picks what happens: {}.",
                        sign_in_outcome(cx).label().to_lowercase()
                    ),
                    theme,
                )),
            SignInPhase::Waiting => body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S3))
                        .child(spinner(20.0).label("waiting", "Waiting for your browser"))
                        .child(text::readable(
                            "waiting-host",
                            if create {
                                format!("Creating your account at {identity}")
                            } else {
                                format!("Signing in at {identity}")
                            },
                            text::strong,
                            theme,
                        )),
                )
                .child(text::readable(
                    "waiting-about",
                    if create {
                        "Your browser opened the sign-up page. Create your account there with a passkey or password; you'll come back here by yourself."
                    } else {
                        "Your browser opened the sign-in page. Use your passkey or password there; you'll come back here by yourself."
                    },
                    text::secondary,
                    theme,
                ))
                .children(joining)
                .child(
                    toolbar::actions()
                        .justify_start()
                        .child(
                            button(
                                "open-again",
                                "Open browser again",
                                ButtonStyle::Secondary,
                                &self.open_again,
                                theme,
                            )
                            .leading_icon(Icon::ExternalLink)
                            .on_click(cx.listener(|view, _, _, cx| view.open_browser_again(cx))),
                        )
                        .child(
                            button(
                                "copy-sign-in-link",
                                self.copy_label(
                                    "copy-sign-in-link",
                                    if create {
                                        "Copy sign-up link"
                                    } else {
                                        "Copy sign-in link"
                                    },
                                ),
                                ButtonStyle::Secondary,
                                &self.copy_sign_in,
                                theme,
                            )
                            .leading_icon(if self.copied == Some("copy-sign-in-link") {
                                Icon::Check
                            } else {
                                Icon::Copy
                            })
                            .on_click(cx.listener(|view, _, _, cx| view.copy_sign_in_link(cx))),
                        )
                        .child(
                            button(
                                "cancel-sign-in",
                                "Cancel",
                                ButtonStyle::Ghost,
                                &self.cancel_sign_in,
                                theme,
                            )
                            .on_click(cx.listener(|view, _, _, cx| view.cancel_sign_in(cx))),
                        ),
                )
                .child(form::hint(
                    "waiting-hint",
                    "No browser? Copy the link and open it in one.",
                    theme,
                )),
            SignInPhase::Cancelled { here } => body
                .child(text::readable(
                    "cancelled-about",
                    match (here, create) {
                        (true, false) => "You stopped signing in. Nothing was sent.",
                        (true, true) => "You stopped creating your account. Nothing was sent.",
                        (false, false) => "Signing in was cancelled in your browser.",
                        (false, true) => "Creating your account was cancelled in your browser.",
                    },
                    text::secondary,
                    theme,
                ))
                .children(joining)
                .child(start_buttons(self, cx)),
            SignInPhase::Failed(failure) => {
                let failure_row = div()
                    .flex()
                    .items_start()
                    .gap(px(space::S3))
                    .child(media::icon_tile(
                        Icon::CircleAlert,
                        32.0,
                        Tone::Danger,
                        true,
                        theme,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(text::readable(
                                "failed-reason",
                                failure.reason(&identity),
                                text::strong,
                                theme,
                            ))
                            .child(text::readable(
                                "failed-advice",
                                failure.advice(),
                                text::secondary,
                                theme,
                            )),
                    );
                body.child(failure_row).children(joining).child(
                    toolbar::actions()
                        .justify_start()
                        .child(
                            button(
                                "try-again",
                                "Try again",
                                ButtonStyle::Primary,
                                &self.try_again,
                                theme,
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.open_browser(view.flow, cx);
                            })),
                        )
                        .child(
                            button(
                                "copy-details",
                                self.copy_label("copy-details", "Copy details"),
                                ButtonStyle::Secondary,
                                &self.copy_details,
                                theme,
                            )
                            .leading_icon(if self.copied == Some("copy-details") {
                                Icon::Check
                            } else {
                                Icon::Copy
                            })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.copy_failure_details(failure, cx);
                            })),
                        ),
                )
            }
        };
        let join_link = (self.pending_invite.is_none()
            && matches!(
                self.sign_in,
                SignInPhase::Ready | SignInPhase::Cancelled { .. }
            ))
        .then(|| {
            link_row(
                "sign-in-join",
                Some("New here?"),
                "Join with an invite",
                &self.sign_in_join,
                theme,
                cx,
                |view, window, cx| view.go(Step::Join, window, cx),
            )
        });
        frame(Step::SignIn.screen().id, "this server's sign-in", cx)
            .h_auto()
            .empty(
                Icon::Lock,
                "Sign-in isn't set up yet",
                "An admin needs to connect this server to its identity server first.",
            )
            .denied("This account is turned off. Ask a workspace admin to turn it back on.")
            .child(body)
            .children(join_link)
    }
}
