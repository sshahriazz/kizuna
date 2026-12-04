//! Join by invite (slices 3.2, 4.2; mock): the way in with an invite link.
//!
//! - **Enter:** an invite link or code, checked as it is typed (a wrong
//!   character or too many says so at once; the rest on Enter). Invalid,
//!   expired and used-up invites say so under the field.
//! - **Preview:** the workspace (icon, name), who invited you, how many
//!   members, when the invite expires; **Accept invite** or **Not now**.
//! - **Account** (after accepting): joining needs an account, made or used
//!   at the identity server (ZITADEL, open sign-up) in the browser: **Create
//!   an account** or **Sign in**, the same browser flow as the sign-in
//!   screen ([`crate::sign_in`]). Once the browser comes back signed in, the
//!   invite is accepted and its workspace opens.
//!
//! "Already have an account? Sign in" goes to signing in instead.
//!
//! Mock: the codes in [`crate::mock_invites::INVITES`]; no browser opens.

use gpui::{
    App, Context, FocusHandle, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::frame;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, card, form, media, text, toolbar};

use crate::mock_invites::{self, Invite, InviteProblem};
use crate::sign_in::BrowserFlow;
use crate::{Onboarding, Step, link_row, set_error, text as field_text};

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
    /// A whole code, `XXXX-XXXX` in upper case.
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

/// Reads an invite link (`…/invite/<code>`) or a bare code.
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

impl Onboarding {
    #[must_use]
    pub fn join_phase(&self) -> JoinPhase {
        self.join
    }

    pub(crate) fn reset_join(&mut self, cx: &mut Context<Self>) {
        self.join = JoinPhase::Enter;
        self.joining = None;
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
        self.enter = true;
        self.copied = None;
        cx.notify();
    }

    /// As the code is typed: says at once what can't become a code.
    pub(crate) fn check_invite_as_typed(&mut self, cx: &mut Context<Self>) {
        let error = match parse_invite(&field_text(&self.invite_code, cx)) {
            Parsed::Wrong(why) => Some(why),
            Parsed::Code(_) | Parsed::Incomplete(_) => None,
        };
        set_error(&self.invite_code, error, cx);
        cx.notify();
    }

    /// Enter or "Continue": finds the invite, or says what's wrong.
    pub(crate) fn look_up_invite(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let code = match parse_invite(&field_text(&self.invite_code, cx)) {
            Parsed::Code(code) => code,
            Parsed::Incomplete(why) | Parsed::Wrong(why) => {
                set_error(&self.invite_code, Some(why), cx);
                return;
            }
        };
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
        self.joining = Some(invite);
        self.announce(
            format!("Invite to {} from {}.", invite.workspace, invite.inviter),
            false,
        );
        self.set_join_phase(JoinPhase::Preview, cx);
    }

    /// "Accept invite": joining needs an account; sign in or make one.
    fn accept_invite(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.joining else {
            return;
        };
        self.announce(
            format!(
                "To join {}, sign in or create an account in your browser.",
                invite.workspace
            ),
            false,
        );
        self.set_join_phase(JoinPhase::Account, cx);
    }

    /// "Create an account" or "Sign in" for the accepted invite: the
    /// sign-in screen's browser flow, which joins the workspace when it
    /// comes back signed in.
    fn account_for_invite(&mut self, flow: BrowserFlow, cx: &mut Context<Self>) {
        let Some(invite) = self.joining else {
            return;
        };
        let from = self.join_from;
        self.set_step(Step::SignIn, cx);
        self.join_from = from;
        self.pending_invite = Some(invite);
        self.open_browser(flow, cx);
    }

    /// Esc on the sign-in screen while it signs in for an invite: back to
    /// that invite.
    pub(crate) fn back_to_invite(&mut self, invite: &'static Invite, cx: &mut Context<Self>) {
        let from = self.join_from;
        self.set_step(Step::Join, cx);
        self.join_from = from;
        self.joining = Some(invite);
        self.join = JoinPhase::Account;
    }

    /// "Not now" and Esc: a step back.
    pub(crate) fn join_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.join {
            JoinPhase::Account => self.set_join_phase(JoinPhase::Preview, cx),
            JoinPhase::Preview => self.set_join_phase(JoinPhase::Enter, cx),
            JoinPhase::Enter => self.go(self.join_from, window, cx),
        }
    }

    pub(crate) fn join_titles(&self) -> (SharedString, SharedString) {
        let server = &self.current_server().name;
        let (title, subtitle) = match (self.join, self.joining) {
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
        let body = match (self.join, self.joining) {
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
                        "Continue",
                        ButtonStyle::Primary,
                        &self.look_up,
                        theme,
                    )
                    .on_click(cx.listener(|view, _, window, cx| view.look_up_invite(window, cx))),
                )
                .child(form::hint(
                    "mock-hint",
                    "Mock invites: 8XK2-PQ7M (valid), 3RTY-EXPD (expired), 7FUL-LUSD (used up).",
                    theme,
                )),
        };
        let sign_in_link = matches!(self.join, JoinPhase::Enter | JoinPhase::Preview).then(|| {
            link_row(
                "join-sign-in",
                Some("Already have an account?"),
                "Sign in",
                &self.join_sign_in,
                theme,
                cx,
                |view, window, cx| view.go(Step::SignIn, window, cx),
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

    fn invite_card(invite: &Invite, theme: &Theme) -> gpui::Div {
        card::panel(theme)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::S3))
            .child(media::monogram(
                invite.initials,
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
                        invite.workspace,
                        text::strong,
                        theme,
                    ))
                    .child(text::readable(
                        "invite-from",
                        format!("{} invited you", invite.inviter),
                        text::secondary,
                        theme,
                    ))
                    .child(text::readable(
                        "invite-facts",
                        format!(
                            "{} members · Invite expires {}",
                            invite.members, invite.expires
                        ),
                        text::muted,
                        theme,
                    )),
            )
    }

    fn preview(
        &self,
        body: gpui::Div,
        invite: &Invite,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        body.child(Self::invite_card(invite, theme)).child(
            toolbar::actions()
                .justify_start()
                .child(
                    button(
                        "accept-invite",
                        "Accept invite",
                        ButtonStyle::Primary,
                        &self.accept,
                        theme,
                    )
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
                    .on_click(cx.listener(|view, _, window, cx| view.join_back(window, cx))),
                ),
        )
    }

    fn account(
        &self,
        body: gpui::Div,
        invite: &Invite,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let identity = self.current_server().identity.clone();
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
