//! Join by invite (slices 3.2, 4.2): the way in with an invite link.
//!
//! - **Enter:** an invite link or code, checked as it is typed (a wrong
//!   character or too many says so at once; the rest on Enter). Invalid,
//!   unknown, expired, used-up and revoked invites say so under the field.
//! - **Preview:** the workspace (icon, name), who invited you, how many
//!   members, when the invite expires; **Accept invite** or **Not now**.
//! - **Account** (accepting while signed out): joining needs an account,
//!   made or used at the identity server (open sign-up) in the browser:
//!   **Create an account** or **Sign in**, the same browser flow as the
//!   sign-in screen ([`crate::sign_in`]). Once the browser comes back signed
//!   in (and a new account has chosen its username), the invite is accepted
//!   and its workspace opens.
//!
//! "Already have an account? Sign in" goes to signing in instead (not shown
//! to someone signed in already). Live, from a preview, it signs in for that
//! invite, which is then joined as after Accept.
//!
//! Live (the app has a server): codes are the server's 12 characters
//! ([`invites::parse`], forgiving look-alikes); Continue asks the server for
//! the preview ([`kizuna_session::Session::preview_invite`], no session
//! needed), and accepting while signed in joins at once
//! ([`kizuna_session::Session::accept_invite`]), opening the workspace the
//! server answers with. The simulation: the 8-character codes in
//! [`crate::mock_invites::INVITES`] (the hint lists them); no browser opens
//! and nothing is joined anywhere.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    App, Context, FocusHandle, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use kizuna_session::{
    BackendError, InvitePreview, PreviewFailure, Reply, Session, Workspace, invites,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::frame;
use kizuna_ui_kit::status::error_state;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, avatar, card, form, media, text, toolbar};

use crate::mock_invites::{self, Invite, InviteProblem};
use crate::sign_in::BrowserFlow;
use crate::{Onboarding, OnboardingEvent, Step, link_row, set_error, text as field_text};

/// Where joining is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinPhase {
    /// Typing the invite link or code.
    Enter,
    /// Looking at the invite.
    Preview,
    /// Accepted: sign in or create an account to join.
    Account,
}

/// What an invite link or code says, as far as it has been typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parsed {
    /// A whole code: `XXXX-XXXX` in upper case (the simulation), or the
    /// server's canonical 12 characters (live).
    Code(String),
    /// Not finished: fine while typing; on Enter, this is what's missing.
    Incomplete(&'static str),
    /// Wrong whatever comes next.
    Wrong(&'static str),
}

const EMPTY: &str = "Paste the invite link, or type its code.";
const NOT_A_LINK: &str =
    "That isn't an invite link. They look like https://chat.example.org/invite/8XK2-PQ7M.";
const CODE_SHAPE: &str = "An invite code has 8 letters and digits, like 8XK2-PQ7M.";
const CODE_CHARACTERS: &str = "Invite codes have only letters, digits and a dash.";

/// What the field says while the server looks the invite up.
pub(crate) const LOOKING_UP: &str = "Looking up the invite…";

/// Reads a simulated invite link (`…/invite/<code>`) or a bare 8-character
/// code. Live invites are read by [`invites::parse`].
pub(crate) fn parse_invite(input: &str) -> Parsed {
    let input = input.trim();
    if input.is_empty() {
        return Parsed::Incomplete(EMPTY);
    }
    // ASCII lower-casing keeps byte offsets, so `at` indexes `input` too.
    let lower = input.to_ascii_lowercase();
    let code = if lower.starts_with("http") || input.contains('/') {
        match lower.find("/invite/") {
            Some(at) => input[at + "/invite/".len()..].trim_end_matches('/'),
            None => return Parsed::Incomplete(NOT_A_LINK),
        }
    } else {
        input
    };
    if code
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '-'))
    {
        return Parsed::Wrong(CODE_CHARACTERS);
    }
    let chars: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    match chars.len() {
        0..8 => Parsed::Incomplete(CODE_SHAPE),
        8 => Parsed::Code(format!("{}-{}", &chars[..4], &chars[4..])),
        _ => Parsed::Wrong(CODE_SHAPE),
    }
}

/// A live invite link or code, as the server reads it.
pub(crate) fn parse_live(input: &str) -> Parsed {
    match invites::parse(input) {
        invites::Parsed::Code(code) => Parsed::Code(code),
        invites::Parsed::Incomplete(why) => Parsed::Incomplete(why),
        invites::Parsed::Wrong(why) => Parsed::Wrong(why),
    }
}

/// An invite as the screens show it (from the simulation or the server).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Card {
    /// What accepting sends: canonical (live), or `XXXX-XXXX`.
    pub(crate) code: String,
    pub(crate) workspace: SharedString,
    pub(crate) initials: SharedString,
    pub(crate) inviter: SharedString,
    /// "Mei Chen invited you", "Invited by Ada".
    pub(crate) from: SharedString,
    /// "42 members · Invite expires in 6 days".
    pub(crate) facts: SharedString,
}

impl Card {
    fn mock(invite: &Invite) -> Self {
        Self {
            code: invite.code.to_owned(),
            workspace: invite.workspace.into(),
            initials: invite.initials.into(),
            inviter: invite.inviter.into(),
            from: format!("{} invited you", invite.inviter).into(),
            facts: format!(
                "{} members · Invite expires {}",
                invite.members, invite.expires
            )
            .into(),
        }
    }

    /// The server's preview, `now_ms` being now (Unix milliseconds).
    pub(crate) fn live(preview: &InvitePreview, now_ms: i64) -> Self {
        let members = match preview.member_count {
            1 => "1 member".to_owned(),
            n => format!("{n} members"),
        };
        let expires = match preview.expires_at_ms {
            None => "Never expires".to_owned(),
            Some(at) => format!("Invite expires {}", expires_in_words(at, now_ms)),
        };
        Self {
            code: preview.code.clone(),
            workspace: preview.workspace_name.clone().into(),
            initials: avatar::initials(&preview.workspace_name, 2).into(),
            inviter: preview.inviter.clone().into(),
            from: format!("Invited by {}", preview.inviter).into(),
            facts: format!("{members} · {expires}").into(),
        }
    }
}

/// When an invite expiring at `at_ms` does, from `now_ms`: "in 7 days",
/// "in 20 minutes" (the wording: [`invites::time_left`]), or "now".
pub(crate) fn expires_in_words(at_ms: i64, now_ms: i64) -> String {
    invites::time_left(at_ms, now_ms).map_or_else(|| "now".to_owned(), |t| format!("in {t}"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `then` after `said` ("Signed in. Joining Garden…").
fn after(said: &str, then: &str) -> String {
    if said.is_empty() {
        then.to_owned()
    } else {
        format!("{said} {then}")
    }
}

impl Onboarding {
    #[must_use]
    pub fn join_phase(&self) -> JoinPhase {
        self.join
    }

    /// The server is looking the invite up (live).
    #[must_use]
    pub fn looking_up_invite(&self) -> bool {
        self.looking_up.is_some()
    }

    /// Joining is waiting for the server (live).
    #[must_use]
    pub fn accepting_invite(&self) -> bool {
        self.accepting.is_some()
    }

    pub(crate) fn reset_join(&mut self, cx: &mut Context<Self>) {
        self.join = JoinPhase::Enter;
        self.joining = None;
        self.looking_up = None;
        self.accepting = None;
        self.join_error = None;
        self.invite_code.update(cx, |f, cx| {
            f.update_editor(cx, |e| e.clear());
            f.set_error(None, cx);
        });
    }

    pub(crate) fn join_first_control(&self, cx: &App) -> FocusHandle {
        match self.join {
            JoinPhase::Enter => self.invite_code.read(cx).focus_handle().clone(),
            JoinPhase::Preview => self.accept.clone(),
            JoinPhase::Account => self.join_create.clone(),
        }
    }

    fn set_join_phase(&mut self, phase: JoinPhase, cx: &mut Context<Self>) {
        self.join = phase;
        self.join_error = None;
        self.enter = true;
        self.copied = None;
        cx.notify();
    }

    /// The live session, when it is signed in.
    fn signed_in_session(&self, cx: &App) -> Option<gpui::Entity<Session>> {
        let (session, _) = self.live.as_ref()?;
        session
            .read(cx)
            .account()
            .is_some()
            .then(|| session.clone())
    }

    /// What `input` says as an invite: the server's codes when live, else
    /// the simulation's.
    pub(crate) fn read_invite(&self, input: &str) -> Parsed {
        if self.live.is_some() {
            parse_live(input)
        } else {
            parse_invite(input)
        }
    }

    /// As the code is typed: says at once what can't become a code.
    pub(crate) fn check_invite_as_typed(&mut self, cx: &mut Context<Self>) {
        let error = match self.read_invite(&field_text(&self.invite_code, cx)) {
            Parsed::Wrong(why) => Some(why),
            Parsed::Code(_) | Parsed::Incomplete(_) => None,
        };
        set_error(&self.invite_code, error, cx);
        cx.notify();
    }

    /// Enter or "Continue": finds the invite, or says what's wrong.
    pub(crate) fn look_up_invite(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let code = match self.read_invite(&field_text(&self.invite_code, cx)) {
            Parsed::Code(code) => code,
            Parsed::Incomplete(why) | Parsed::Wrong(why) => {
                set_error(&self.invite_code, Some(why), cx);
                return;
            }
        };
        if let Some((session, _)) = self.live.clone() {
            self.look_up_live(code, &session, cx);
            return;
        }
        let Some(invite) = mock_invites::find(&code) else {
            set_error(
                &self.invite_code,
                Some("There's no invite with that code. Check it, or ask for a new link."),
                cx,
            );
            return;
        };
        let problem = invite.problem.map(|p| match p {
            InviteProblem::Expired(when) => format!(
                "This invite expired {when}. Ask {} for a new one.",
                invite.inviter
            ),
            InviteProblem::UsedUp => format!(
                "This invite has been used as many times as it allows. Ask {} for a new one.",
                invite.inviter
            ),
        });
        if let Some(problem) = problem {
            set_error(&self.invite_code, Some(&problem), cx);
            return;
        }
        set_error(&self.invite_code, None, cx);
        self.show_invite(Card::mock(invite), cx);
    }

    /// Live: asks the server what invite `code` leads to (off the UI thread).
    fn look_up_live(
        &mut self,
        code: String,
        session: &gpui::Entity<Session>,
        cx: &mut Context<Self>,
    ) {
        if self.looking_up.as_ref().is_some_and(|(c, _)| *c == code) {
            return;
        }
        set_error(&self.invite_code, None, cx);
        self.announce(LOOKING_UP, false);
        let preview = session.read(cx).preview_invite(code.clone(), cx);
        let asked = code.clone();
        let task = cx.spawn(async move |this, cx| {
            let answer = preview.await;
            this.update(cx, |view, cx| view.invite_found(&asked, answer, cx))
                .ok();
        });
        self.looking_up = Some((code, task));
        cx.notify();
    }

    /// Live: the server's answer about invite `code`.
    fn invite_found(
        &mut self,
        code: &str,
        answer: Result<InvitePreview, PreviewFailure>,
        cx: &mut Context<Self>,
    ) {
        if self.looking_up.as_ref().is_none_or(|(c, _)| c != code) {
            return;
        }
        self.looking_up = None;
        // Typed over meanwhile: this answer is for a code no longer there.
        let still = self.read_invite(&field_text(&self.invite_code, cx));
        if self.step != Step::Join || still != Parsed::Code(code.to_owned()) {
            cx.notify();
            return;
        }
        match answer {
            Ok(preview) => match preview.problem {
                Some(problem) => self.invite_refused(&problem.message(&preview.inviter), cx),
                None => {
                    set_error(&self.invite_code, None, cx);
                    self.show_invite(Card::live(&preview, now_ms()), cx);
                }
            },
            // Unknown, not a code, too many lookups (the code stays to try
            // again), the server down: all said as the server says them.
            Err(failure) => self.invite_refused(&failure.message, cx),
        }
    }

    /// The invite can't be used: why, under the field and read out.
    fn invite_refused(&mut self, why: &str, cx: &mut Context<Self>) {
        set_error(&self.invite_code, Some(why), cx);
        self.announce(why.to_owned(), true);
        cx.notify();
    }

    fn show_invite(&mut self, invite: Card, cx: &mut Context<Self>) {
        self.announce(
            format!("Invite to {} from {}.", invite.workspace, invite.inviter),
            false,
        );
        self.joining = Some(invite);
        self.set_join_phase(JoinPhase::Preview, cx);
    }

    /// "Accept invite": joins at once when signed in to the server; else
    /// joining needs an account first: sign in or make one.
    pub(crate) fn accept_invite(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.joining.clone() else {
            return;
        };
        if self.signed_in_session(cx).is_some() {
            self.send_accept("", cx);
            return;
        }
        self.announce(
            format!(
                "To join {}, sign in or create an account in your browser.",
                invite.workspace
            ),
            false,
        );
        self.set_join_phase(JoinPhase::Account, cx);
    }

    /// Live and signed in: asks the server to join the invite on show
    /// (`said`: what happened just before, said first).
    pub(crate) fn send_accept(&mut self, said: &str, cx: &mut Context<Self>) {
        if self.accepting.is_some() {
            return;
        }
        let (Some(session), Some(invite)) = (self.signed_in_session(cx), self.joining.clone())
        else {
            return;
        };
        let code = invite.code.clone();
        let id = session.update(cx, |s, cx| s.accept_invite(code, cx));
        self.accepting = Some(id);
        self.join_error = None;
        self.announce(
            after(said, &format!("Joining {}…", invite.workspace)),
            false,
        );
        cx.notify();
    }

    /// Live: the server's answer to joining.
    pub(crate) fn invite_accepted(
        &mut self,
        result: &Result<Reply, BackendError>,
        cx: &mut Context<Self>,
    ) {
        self.accepting = None;
        match result {
            Ok(Reply::Joined(Workspace { id, name, .. })) => {
                self.announce(format!("Joined {name}."), false);
                cx.emit(OnboardingEvent::Done {
                    workspace: name.clone().into(),
                    id: Some(id.clone().into()),
                });
            }
            Ok(_) => {}
            Err(e) => {
                let why: SharedString = match e {
                    BackendError::RateLimited { .. } => {
                        "You're joining too fast. Try again in a moment.".into()
                    }
                    BackendError::Server(why) => why.clone().into(),
                };
                self.announce(why.clone(), true);
                self.join_error = Some(why);
            }
        }
        cx.notify();
    }

    /// "Create an account" or "Sign in" for the accepted invite: the
    /// sign-in screen's browser flow, which joins the workspace when it
    /// comes back signed in.
    fn account_for_invite(&mut self, flow: BrowserFlow, cx: &mut Context<Self>) {
        let Some(invite) = self.joining.clone() else {
            return;
        };
        let from = self.join_from;
        self.set_step(Step::SignIn, cx);
        self.join_from = from;
        self.pending_invite = Some(invite);
        self.open_browser(flow, cx);
    }

    /// "Already have an account? Sign in". Live, with an invite on show:
    /// signs in for it (joined once back, like Accept → Sign in). Else
    /// (and always in the simulation): the sign-in screen.
    fn sign_in_from_join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.live.is_some() && self.join == JoinPhase::Preview && self.joining.is_some() {
            self.account_for_invite(BrowserFlow::SignIn, cx);
        } else {
            self.go(Step::SignIn, window, cx);
        }
    }

    /// Esc on the sign-in screen while it signs in for an invite: back to
    /// that invite.
    pub(crate) fn back_to_invite(&mut self, invite: Card, cx: &mut Context<Self>) {
        let from = self.join_from;
        self.set_step(Step::Join, cx);
        self.join_from = from;
        self.joining = Some(invite);
        self.join = JoinPhase::Account;
    }

    /// Live: signed in (and the username chosen) for `invite`: shows it and
    /// joins it (`said`: "Signed in.").
    pub(crate) fn join_after_sign_in(&mut self, invite: Card, said: &str, cx: &mut Context<Self>) {
        let from = self.join_from;
        self.set_step(Step::Join, cx);
        self.join_from = from;
        self.joining = Some(invite);
        self.join = JoinPhase::Preview;
        self.send_accept(said, cx);
    }

    /// "Not now" and Esc: a step back (not while joining).
    pub(crate) fn join_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.accepting.is_some() {
            return;
        }
        match self.join {
            JoinPhase::Account => self.set_join_phase(JoinPhase::Preview, cx),
            JoinPhase::Preview => self.set_join_phase(JoinPhase::Enter, cx),
            JoinPhase::Enter => self.go(self.join_from, window, cx),
        }
    }

    pub(crate) fn join_titles(&self) -> (SharedString, SharedString) {
        let server = &self.current_server().name;
        let (title, subtitle) = match (self.join, &self.joining) {
            (JoinPhase::Preview, Some(invite)) => (
                "You're invited",
                format!("To {} on {server}.", invite.workspace),
            ),
            (JoinPhase::Account, Some(invite)) => (
                "Sign in to join",
                format!("{} is one step away.", invite.workspace),
            ),
            _ => (
                "Join with an invite",
                "Paste the invite link someone sent you, or type its code.".to_owned(),
            ),
        };
        (title.into(), subtitle.into())
    }

    pub(crate) fn join_screen(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let body = div().flex().flex_col().gap(px(space::S4));
        let looking_up = self.looking_up.is_some();
        let body = match (self.join, &self.joining) {
            (JoinPhase::Preview, Some(invite)) => self.preview(body, invite, theme, cx),
            (JoinPhase::Account, Some(invite)) => self.account(body, invite, theme, cx),
            _ => body
                .child(form::field(
                    "Invite link or code",
                    self.invite_code.clone(),
                    theme,
                ))
                .child(
                    button(
                        "look-up-invite",
                        if looking_up { LOOKING_UP } else { "Continue" },
                        ButtonStyle::Primary,
                        &self.look_up,
                        theme,
                    )
                    .loading(looking_up)
                    .on_click(cx.listener(|view, _, window, cx| view.look_up_invite(window, cx))),
                )
                .children(self.live.is_none().then(|| {
                    form::hint(
                        "mock-hint",
                        "Mock invites: 8XK2-PQ7M (valid), 3RTY-EXPD (expired), 7FUL-LUSD (used up).",
                        theme,
                    )
                })),
        };
        let signed_in = self.signed_in_session(cx).is_some();
        let sign_in_link =
            (!signed_in && matches!(self.join, JoinPhase::Enter | JoinPhase::Preview)).then(|| {
                link_row(
                    "join-sign-in",
                    Some("Already have an account?"),
                    "Sign in",
                    &self.join_sign_in,
                    theme,
                    cx,
                    Self::sign_in_from_join,
                )
            });
        frame(Step::Join.screen().id, "the invite", cx)
            .h_auto()
            .empty(
                Icon::Users,
                "No invite yet",
                "Ask someone in the workspace to send you an invite link.",
            )
            .denied(
                "This server isn't taking new people right now. Ask the person who invited you.",
            )
            .child(body)
            .children(sign_in_link)
    }

    fn invite_card(invite: &Card, theme: &Theme) -> gpui::Div {
        card::panel(theme)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::S3))
            .child(media::monogram(
                invite.initials.clone(),
                theme.colors.accent_solid,
                48.0,
                theme,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(text::readable(
                        "invite-workspace",
                        invite.workspace.clone(),
                        text::strong,
                        theme,
                    ))
                    .child(text::readable(
                        "invite-from",
                        invite.from.clone(),
                        text::secondary,
                        theme,
                    ))
                    .child(text::readable(
                        "invite-facts",
                        invite.facts.clone(),
                        text::muted,
                        theme,
                    )),
            )
    }

    fn preview(
        &self,
        body: gpui::Div,
        invite: &Card,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let accepting = self.accepting.is_some();
        body.child(Self::invite_card(invite, theme))
            .children(
                self.join_error
                    .clone()
                    .map(|why| error_state("join-error", why, theme)),
            )
            .child(
                toolbar::actions()
                    .justify_start()
                    .child(
                        button(
                            "accept-invite",
                            if accepting {
                                "Joining…"
                            } else {
                                "Accept invite"
                            },
                            ButtonStyle::Primary,
                            &self.accept,
                            theme,
                        )
                        .loading(accepting)
                        .on_click(cx.listener(|view, _, _, cx| view.accept_invite(cx))),
                    )
                    .child(
                        button(
                            "not-now",
                            "Not now",
                            ButtonStyle::Secondary,
                            &self.not_now,
                            theme,
                        )
                        .disabled(accepting)
                        .on_click(cx.listener(|view, _, window, cx| view.join_back(window, cx))),
                    ),
            )
    }

    fn account(
        &self,
        body: gpui::Div,
        invite: &Card,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let identity = self.identity_name();
        body.child(Self::invite_card(invite, theme))
            .child(text::readable(
                "account-about",
                format!(
                    "To join, sign in at {identity} in your browser, or create an account there with a passkey or password. Kizuna never sees your password."
                ),
                text::secondary,
                theme,
            ))
            .child(
                toolbar::actions()
                    .justify_start()
                    .child(
                        button(
                            "join-create-account",
                            "Create an account",
                            ButtonStyle::Primary,
                            &self.join_create,
                            theme,
                        )
                        .leading_icon(Icon::ExternalLink)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.account_for_invite(BrowserFlow::CreateAccount, cx);
                        })),
                    )
                    .child(
                        button(
                            "join-sign-in-now",
                            "Sign in",
                            ButtonStyle::Secondary,
                            &self.join_sign_in_now,
                            theme,
                        )
                        .leading_icon(Icon::ExternalLink)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.account_for_invite(BrowserFlow::SignIn, cx);
                        })),
                    ),
            )
            .child(form::hint(
                "account-hint",
                "Then you're in: the invite is accepted when your browser sends you back.",
                theme,
            ))
    }
}
