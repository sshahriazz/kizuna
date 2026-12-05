//! Choose your username (slice 3.1): once, right after a new account's
//! first sign-in. The field starts with the server's proposal (from the
//! identity server's login name); the person keeps it or edits it, and
//! then it's fixed. Checked as it is typed ([`check_username`]); the
//! server has the last word (taken, reserved).
//!
//! Live: `POST /v1/identity/username` with the session. Mock: any valid
//! name is kept unless it is one of the mock taken names (`mei.chen`).

use gpui::{Context, IntoElement, ParentElement, Styled, div, px};
use kizuna_client_core::sign_in::{self as client_sign_in, ErrorCode, check_username};
use kizuna_ui_kit::Theme;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::screen::frame;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{form, text};

use crate::{Onboarding, Step, set_error};

/// The length rule, which waits for Continue rather than nagging as the
/// first letters go in.
const LENGTH_RULE: &str = "Use 3 to 32 characters.";

impl Onboarding {
    /// Starts the field at the server's proposal.
    pub(crate) fn propose_username(&mut self, proposal: &str, cx: &mut Context<Self>) {
        self.username.update(cx, |field, cx| {
            field.set_error(None, cx);
            field.update_editor(cx, |editor| {
                editor.clear();
                editor.insert_text(proposal);
            });
        });
    }

    /// What's in the field, without a leading `@`.
    fn chosen_username(&self, cx: &gpui::App) -> String {
        let name = crate::text(&self.username, cx);
        name.strip_prefix('@').unwrap_or(&name).to_owned()
    }

    pub(crate) fn check_username_as_typed(&mut self, cx: &mut Context<Self>) {
        let name = self.chosen_username(cx);
        let error = check_username(&name).err().filter(|e| *e != LENGTH_RULE);
        set_error(&self.username, error, cx);
        cx.notify();
    }

    /// "Continue": keeps the username, then on.
    pub fn confirm_username(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) {
        if self.saving_username {
            return;
        }
        let name = self.chosen_username(cx);
        if let Err(error) = check_username(&name) {
            set_error(&self.username, Some(error), cx);
            self.announce(error, true);
            cx.notify();
            return;
        }
        set_error(&self.username, None, cx);
        let Some((session, base)) = self.live.clone() else {
            let taken = crate::mock_invites::TAKEN_USERNAMES.contains(&name.as_str());
            if taken {
                self.username_refused("That username is taken.", cx);
            } else {
                self.username_kept(&name, cx);
            }
            return;
        };
        let Some(token) = session.read(cx).account().map(|a| a.token.clone()) else {
            // Signed out meanwhile (the app shows sign-in again).
            self.username_refused("You were signed out. Sign in again to continue.", cx);
            return;
        };
        self.saving_username = true;
        self.announce("Saving your username…", false);
        cx.notify();
        self._saving = Some(cx.spawn(async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async move { client_sign_in::confirm_username(&base, &token, &name) })
                .await;
            this.update(cx, |view, cx| {
                view.saving_username = false;
                view._saving = None;
                match answer {
                    Ok(principal) => {
                        let username = principal.username.clone();
                        session.update(cx, |s, cx| s.update_principal(principal, cx));
                        view.username_kept(&username, cx);
                    }
                    // Chosen already (another device): on with that one.
                    Err(failure) if failure.code == Some(ErrorCode::UsernameFixed) => {
                        view.username_kept(&view.chosen_username(cx), cx);
                    }
                    Err(failure) => view.username_refused(&failure.message, cx),
                }
            })
            .ok();
        }));
    }

    fn username_kept(&mut self, username: &str, cx: &mut Context<Self>) {
        let invite = self.then_join.take();
        self.finish_onboarding_sign_in(&format!("You're @{username}."), invite, cx);
    }

    fn username_refused(&mut self, why: &str, cx: &mut Context<Self>) {
        set_error(&self.username, Some(why), cx);
        self.announce(why.to_owned(), true);
        cx.notify();
    }

    pub(crate) fn username_screen(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        frame(Step::Username.screen().id, "your username", cx)
            .h_auto()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(text::readable(
                        "username-about",
                        "Pick the name people use to mention you, like @sam. You can change your display name any time, but not this.",
                        text::secondary,
                        theme,
                    ))
                    .child(form::field("Username", self.username.clone(), theme))
                    .child(form::hint(
                        "username-hint",
                        "3 to 32 characters: lowercase letters, digits, _ and .",
                        theme,
                    ))
                    .child(
                        button(
                            "confirm-username",
                            if self.saving_username {
                                "Saving…"
                            } else {
                                "Continue"
                            },
                            ButtonStyle::Primary,
                            &self.confirm_username,
                            theme,
                        )
                        .loading(self.saving_username)
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.confirm_username(window, cx);
                        })),
                    ),
            )
    }
}
