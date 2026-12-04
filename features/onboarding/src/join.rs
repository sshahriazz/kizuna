//! Join by invite (slices 3.2, 4.2; mock): the way in for someone new.
//!
//! - **Enter:** an invite link or code, checked as it is typed (a wrong
//!   character or too many says so at once; the rest on Enter). Invalid,
//!   expired and used-up invites say so under the field.
//! - **Preview:** the workspace (icon, name), who invited you, how many
//!   members, when the invite expires; **Accept invite** or **Not now**.
//! - **Enrol** (after accepting, as someone new): Kizuna made your account
//!   at the identity server (Kanidm), and a one-time link sets up a passkey
//!   or password there: **Open in browser**, **Copy link**, **Show QR code**
//!   (to set it up on a phone). The link works once and expires in an hour;
//!   an expired one offers **Get a new link**. Then **I've set it up: sign
//!   in**.
//!
//! "Already have an account? Sign in" goes to signing in instead.
//!
//! Mock: the codes in [`crate::mock_invites::INVITES`]; the links lead
//! nowhere and no browser opens.

use std::rc::Rc;

use gpui::{
    App, Context, FocusHandle, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::screen::frame;
use kizuna_ui_kit::status::divider;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{Theme, card, form, media, text, toolbar};

use crate::mock_invites::{self, Invite, InviteProblem};
use crate::{Onboarding, Step, link_row, set_error, text as field_text};

/// How long an enrolment link lasts, in words.
const ENROL_LINK_LASTS: &str = "1 hour";

/// Where joining is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinPhase {
    /// Typing the invite link or code.
    Enter,
    /// Looking at the invite.
    Preview,
    /// Accepted: setting up a passkey or password (`expired`: the link
    /// has, so get a new one).
    Enrol { expired: bool },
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

/// `link`'s QR code: its width in modules and which are dark.
pub(crate) fn qr_modules(link: &str) -> Option<(usize, Rc<[bool]>)> {
    let code = qrcode::QrCode::new(link.as_bytes()).ok()?;
    let dark = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Some((code.width(), dark))
}

impl Onboarding {
    #[must_use]
    pub fn join_phase(&self) -> JoinPhase {
        self.join
    }

    /// The enrolment link on offer (empty before accepting).
    #[must_use]
    pub fn enrol_link(&self) -> SharedString {
        self.enrol_link.clone()
    }

    /// Whether the enrolment link shows as a QR code.
    #[must_use]
    pub fn qr_shown(&self) -> bool {
        self.qr_shown && self.qr.is_some()
    }

    pub(crate) fn reset_join(&mut self, cx: &mut Context<Self>) {
        self.join = JoinPhase::Enter;
        self.joining = None;
        self.qr_shown = false;
        self.invite_code.update(cx, |f, cx| {
            f.update_editor(cx, |e| e.clear());
            f.set_error(None, cx);
        });
    }

    pub(crate) fn join_first_control(&self, cx: &App) -> FocusHandle {
        match self.join {
            JoinPhase::Enter => self.invite_code.read(cx).focus_handle().clone(),
            JoinPhase::Preview => self.accept.clone(),
            JoinPhase::Enrol { expired: false } => self.open_enrol.clone(),
            JoinPhase::Enrol { expired: true } => self.new_link.clone(),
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

    /// "Accept invite", as someone new: the account is made; set up how
    /// you sign in.
    fn accept_invite(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.joining else {
            return;
        };
        self.issue_link(invite, cx);
        if invite.enrolment_expired {
            self.announce(
                "Invite accepted, but its sign-in setup link has expired. Get a new link.",
                true,
            );
        } else {
            self.announce(
                format!(
                    "Invite accepted. Set up how you sign in: the link works once and expires in {ENROL_LINK_LASTS}."
                ),
                false,
            );
        }
        self.set_join_phase(
            JoinPhase::Enrol {
                expired: invite.enrolment_expired,
            },
            cx,
        );
    }

    /// A new enrolment link (mock: the shape of Kanidm's credential reset
    /// link, with a made-up token).
    fn issue_link(&mut self, invite: &Invite, cx: &mut Context<Self>) {
        const TOKENS: [&str; 3] = ["r7mq-v2xc-k8dw", "h4tz-p9kd-m3sa", "b6nw-q3fy-t5jh"];
        let token = TOKENS[self.links_issued as usize % TOKENS.len()];
        self.links_issued += 1;
        let link = format!(
            "https://{}/ui/reset?token={}-{token}",
            self.current_server().identity,
            invite.code.to_ascii_lowercase().replace('-', ""),
        );
        self.qr = qr_modules(&link);
        self.enrol_link = link.into();
        self.qr_shown = false;
        cx.notify();
    }

    fn get_new_link(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.joining else {
            return;
        };
        self.issue_link(invite, cx);
        self.announce(
            format!("New link ready. It works once and expires in {ENROL_LINK_LASTS}."),
            false,
        );
        self.set_join_phase(JoinPhase::Enrol { expired: false }, cx);
    }

    fn open_enrolment(&mut self, cx: &mut Context<Self>) {
        let identity = self.current_server().identity.clone();
        self.announce(
            format!("Opened {identity} in your browser. Set up your passkey or password there."),
            false,
        );
        cx.notify();
    }

    fn copy_enrolment_link(&mut self, cx: &mut Context<Self>) {
        self.announce("Link copied.", false);
        self.copy("copy-enrol-link", self.enrol_link.to_string(), cx);
    }

    fn toggle_qr(&mut self, cx: &mut Context<Self>) {
        self.qr_shown = !self.qr_shown;
        self.announce(
            if self.qr_shown {
                "QR code shown. Scan it with your phone's camera."
            } else {
                "QR code hidden."
            },
            false,
        );
        cx.notify();
    }

    fn enrolled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Step::SignIn, window, cx);
        self.announce("Now sign in with your new passkey or password.", false);
    }

    /// "Not now" and Esc: a step back.
    pub(crate) fn join_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.join == JoinPhase::Preview {
            self.set_join_phase(JoinPhase::Enter, cx);
        } else {
            self.go(self.join_from, window, cx);
        }
    }

    pub(crate) fn join_titles(&self) -> (SharedString, SharedString) {
        let server = &self.current_server().name;
        let (title, subtitle) = match (self.join, self.joining) {
            (JoinPhase::Preview, Some(invite)) => (
                "You're invited",
                format!("To {} on {server}.", invite.workspace),
            ),
            (JoinPhase::Enrol { expired: false }, _) => (
                "Set up how you sign in",
                "One step left: a passkey or a password.".to_owned(),
            ),
            (JoinPhase::Enrol { expired: true }, _) => (
                "This link has expired",
                "Get a new one; it only takes a moment.".to_owned(),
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
            (JoinPhase::Enrol { expired: false }, _) => self.enrol(body, theme, cx),
            (JoinPhase::Enrol { expired: true }, _) => self.enrol_expired(body, theme, cx),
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
                    "Mock invites: 8XK2-PQ7M (new account), 4LTE-7QWZ (its setup link has expired), 3RTY-EXPD (expired), 7FUL-LUSD (used up).",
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

    fn preview(
        &self,
        body: gpui::Div,
        invite: &Invite,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let server = self.current_server().name.clone();
        body.child(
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
                ),
        )
        .child(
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
        .child(form::hint(
            "accept-hint",
            format!(
                "New to {server}? Accepting makes your account; next you set up a passkey or password."
            ),
            theme,
        ))
    }

    fn enrol(&self, body: gpui::Div, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let server = self.current_server().clone();
        let copied = self.copied == Some("copy-enrol-link");
        let qr = self
            .qr
            .clone()
            .filter(|_| self.qr_shown)
            .map(|(width, dark)| {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S2))
                    .child(media::qr_code(
                        "enrol-qr",
                        "QR code of the setup link. Scan it with your phone's camera to set up a passkey on your phone.",
                        width,
                        dark,
                        200.0,
                    ))
                    .child(text::caption(
                        "Scan with your phone's camera to set up a passkey on it.",
                        theme,
                    ))
            });
        body.child(text::readable(
            "enrol-about",
            format!(
                "Your account on {} is ready. Create a passkey or a password at {}; Kizuna never sees it.",
                server.name, server.identity
            ),
            text::secondary,
            theme,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(space::S2))
                .child(kizuna_ui_kit::icon::icon(
                    Icon::Clock,
                    theme.colors.text_secondary,
                ))
                .child(text::readable(
                    "enrol-expiry",
                    format!("This link works once and expires in {ENROL_LINK_LASTS}."),
                    text::secondary,
                    theme,
                )),
        )
        .child(form::copy_field(
            "enrol-link",
            self.enrol_link.clone(),
            true,
            theme,
        ))
        .child(
            toolbar::actions()
                .justify_start()
                .child(
                    button(
                        "open-enrol",
                        "Open in browser",
                        ButtonStyle::Primary,
                        &self.open_enrol,
                        theme,
                    )
                    .leading_icon(Icon::ExternalLink)
                    .on_click(cx.listener(|view, _, _, cx| view.open_enrolment(cx))),
                )
                .child(
                    button(
                        "copy-enrol-link",
                        self.copy_label("copy-enrol-link", "Copy link"),
                        ButtonStyle::Secondary,
                        &self.copy_enrol,
                        theme,
                    )
                    .leading_icon(if copied { Icon::Check } else { Icon::Copy })
                    .on_click(cx.listener(|view, _, _, cx| view.copy_enrolment_link(cx))),
                )
                .child(
                    button(
                        "show-qr",
                        "Show QR code",
                        ButtonStyle::Secondary,
                        &self.show_qr,
                        theme,
                    )
                    .toggled(self.qr_shown)
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_qr(cx))),
                ),
        )
        .children(qr)
        .child(divider(theme))
        .child(
            button(
                "enrolled",
                "I've set it up: sign in",
                ButtonStyle::Secondary,
                &self.enrolled,
                theme,
            )
            .on_click(cx.listener(|view, _, window, cx| view.enrolled(window, cx))),
        )
    }

    fn enrol_expired(&self, body: gpui::Div, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        body.child(
            div()
                .flex()
                .items_start()
                .gap(px(space::S3))
                .child(media::icon_tile(
                    Icon::Clock,
                    32.0,
                    Tone::Warning,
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
                            "expired-what",
                            "Your sign-in setup link has expired.",
                            text::strong,
                            theme,
                        ))
                        .child(text::readable(
                            "expired-why",
                            format!(
                                "Links work once, for {ENROL_LINK_LASTS}. Your account is still there: get a new link to set up your passkey or password."
                            ),
                            text::secondary,
                            theme,
                        )),
                ),
        )
        .child(
            button(
                "new-link",
                "Get a new link",
                ButtonStyle::Primary,
                &self.new_link,
                theme,
            )
            .leading_icon(Icon::RefreshCw)
            .on_click(cx.listener(|view, _, _, cx| view.get_new_link(cx))),
        )
    }
}
