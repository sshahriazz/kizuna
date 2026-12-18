//! How the sign-in screen draws each phase (docs/04 §9.10 "Waiting for the browser", §9.11
//! "Sign in": an onboarding page, a primary button with `external-link`, the spinner, a callout
//! and an inline error; every button that opens the browser carries `external-link`, §8.1).
//! The words are v1's.

use std::rc::Rc;

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kizuna_client_host_native::sign_in::Flow;
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::{callout, spinner};
use kizuna_ui_kit::text::secondary;
use kizuna_ui_kit::theme::Tone;
use kizuna_ui_kit::traits::Clickable as _;

use super::sign_in::{Phase, SignIn, SignInEvent};
use crate::failure::{self, Actions};

impl SignIn {
    /// The headline and the sentence under it.
    fn titles(&self) -> (&'static str, String) {
        let create = self.flow == Flow::CreateAccount;
        let host = self.host_name();
        match (&self.phase, create) {
            (Phase::Ready, _) => (
                "Sign in",
                "In your browser, with your passkey or password.".to_owned(),
            ),
            (Phase::Waiting, true) => (
                "Finish creating your account in your browser",
                format!("Kizuna opened {host} in your browser."),
            ),
            (Phase::Waiting, false) => (
                "Finish signing in in your browser",
                format!("Kizuna opened {host} in your browser."),
            ),
            (Phase::Cancelled { .. }, true) => ("Sign-up cancelled", nothing_changed()),
            (Phase::Cancelled { .. }, false) => ("Sign-in cancelled", nothing_changed()),
            (Phase::Failed(_), true) => (
                "Couldn't create your account",
                "Nothing changed on this device.".to_owned(),
            ),
            (Phase::Failed(_), false) => (
                "Couldn't sign you in",
                "Nothing changed on this device.".to_owned(),
            ),
        }
    }

    /// "Sign in" and "Create an account".
    fn ways_in(&self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        [
            button("sign-in", "Sign in")
                .variant(ButtonStyle::Primary)
                .icon_after(Icon::ExternalLink)
                .focusable(&self.focus.sign_in)
                .on_click(cx.listener(|view, _, window, cx| view.start(Flow::SignIn, window, cx)))
                .into_any_element(),
            button("create-account", "Create an account")
                .variant(ButtonStyle::Secondary)
                .icon_after(Icon::ExternalLink)
                .focusable(&self.focus.create)
                .on_click(cx.listener(|view, _, window, cx| {
                    view.start(Flow::CreateAccount, window, cx);
                }))
                .into_any_element(),
        ]
    }

    /// What the phase shows under the headline.
    fn phase_parts(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match &self.phase {
            Phase::Ready => {
                // Why the last session ended, read out as the screen opens.
                let notice = self.notice.clone().map(|notice| {
                    let panel = callout("sign-in-notice", Tone::Warning, notice.clone());
                    live(
                        div()
                            .id("sign-in-notice-live")
                            .role(Role::Status)
                            .aria_label(notice)
                            .child(panel),
                        Politeness::Polite,
                    )
                    .into_any_element()
                });
                notice.into_iter().chain(self.ways_in(cx)).collect()
            }
            Phase::Waiting => {
                let gap = cx.theme().space.s3;
                let actions = div()
                    .flex()
                    .flex_col()
                    .gap(gap)
                    .child(
                        button("sign-in-again", "Open the browser again")
                            .variant(ButtonStyle::Secondary)
                            .icon_after(Icon::ExternalLink)
                            .focusable(&self.focus.again)
                            .on_click(cx.listener(|view, _, _, cx| view.open_again(cx))),
                    )
                    .child(
                        button("sign-in-cancel", "Cancel")
                            .variant(ButtonStyle::Ghost)
                            .focusable(&self.focus.cancel)
                            .on_click(cx.listener(|view, _, window, cx| view.cancel(window, cx))),
                    );
                vec![
                    spinner("sign-in-waiting", "Waiting for your browser…").into_any_element(),
                    actions.into_any_element(),
                ]
            }
            Phase::Cancelled { here } => {
                let create = self.flow == Flow::CreateAccount;
                let words = match (here, create) {
                    (true, false) => "You stopped signing in. Nothing was sent.",
                    (true, true) => "You stopped creating your account. Nothing was sent.",
                    (false, false) => "Signing in was cancelled in your browser.",
                    (false, true) => "Creating your account was cancelled in your browser.",
                };
                let note = callout("sign-in-cancelled", Tone::Neutral, words).into_any_element();
                std::iter::once(note).chain(self.ways_in(cx)).collect()
            }
            Phase::Failed(f) => {
                let flow = self.flow;
                let retry: failure::OnRetry =
                    Rc::new(cx.listener(move |view, _: &ClickEvent, window, cx| {
                        view.start(flow, window, cx)
                    }));
                let actions = Actions {
                    retry: Some(retry),
                    sign_in: None,
                };
                let line = failure::inline("sign-in-failure", f, &self.focus.retry, actions, cx);
                // A sign-in's failures never wait (no `SlowDown`).
                if f.offers_retry() {
                    vec![line]
                } else {
                    std::iter::once(line).chain(self.ways_in(cx)).collect()
                }
            }
        }
    }
}

fn nothing_changed() -> String {
    "Nothing changed. Sign in or create an account when you're ready.".to_owned()
}

impl SignIn {
    /// "Have an invite? Join with an invite" (v1's; S19), while not waiting for the browser.
    fn join_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.phase == Phase::Waiting {
            return None;
        }
        let gap = cx.theme().space.s1;
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(gap)
            .child(secondary("Have an invite?").readable("sign-in-have-invite"))
            .child(
                link("sign-in-join", "Join with an invite")
                    .standalone(true)
                    .focusable(&self.focus.join)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SignInEvent::Join))),
            );
        Some(row.into_any_element())
    }
}

impl Render for SignIn {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, intro) = self.titles();
        let parts = self.phase_parts(cx);
        let join = self.join_row(cx);
        let joining = self.joining.as_ref().map(|workspace| {
            secondary(format!("Signing in to join {workspace}."))
                .readable("sign-in-joining")
                .into_any_element()
        });
        div()
            .id("sign-in")
            .size_full()
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| view.dismiss(window, cx)))
            .child(
                page_body("sign-in-page")
                    .kind(PageKind::Onboarding)
                    .child(headline("sign-in-title", title).intro(intro))
                    .children(joining)
                    .children(parts)
                    .children(join),
            )
    }
}
