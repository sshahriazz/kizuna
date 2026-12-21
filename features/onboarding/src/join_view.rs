//! How the join screen draws each step (docs/04 §9.11 "Join by invite: accept; sign in then
//! join": an onboarding page, a card with the workspace, buttons; every button that opens the
//! browser carries `external-link`, §8.1). The words are v1's.

use gpui::{Context, Window};
use kizuna_client_core::sign_in::host_of;
use kizuna_client_view::onboarding::JoinPhase;
use kizuna_client_view::onboarding::invite::{
    self, ACCEPT, ACCOUNT_TITLE, CONTINUE, ENTER_INTRO, ENTER_TITLE, HAVE_ACCOUNT, InviteCard,
    NOT_NOW, PREVIEW_TITLE, THEN_IN,
};
use kizuna_session::rendered;
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::avatar::{Person, TileKind, rail_tile};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::form::FormField;
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::link::link;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_error;
use kizuna_ui_kit::text::{muted, secondary};

use crate::join::{JoinScreen, Way};
use crate::names::JOIN_VIEW;

/// Where people sign in, as they read it (the server's own words until it is known).
const SIGN_IN_PAGE: &str = "your server's sign-in page";

impl JoinScreen {
    /// The headline and the sentence under it.
    fn titles(&self, cx: &App) -> (&'static str, String) {
        let server = self
            .session
            .read(cx)
            .base_url()
            .map_or_else(|| "this server".to_owned(), host_of);
        match (self.model.phase(), self.model.card()) {
            (JoinPhase::Preview, Some(card)) => (
                PREVIEW_TITLE,
                invite::preview_intro(&card.workspace, &server),
            ),
            (JoinPhase::Account, Some(card)) => {
                (ACCOUNT_TITLE, invite::account_intro(&card.workspace))
            }
            _ => (ENTER_TITLE, ENTER_INTRO.to_owned()),
        }
    }

    /// A failure that isn't about the code (that one is beside the field), with Try again.
    fn failure(
        &self,
        retry: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let error = self.model.error.as_ref().filter(|e| !e.invalid)?;
        let line = inline_error("join-failed", error.text.clone());
        let line = if error.retry {
            line.focusable(&self.focus.retry)
                .on_retry(cx.listener(move |v, _, _, cx| retry(v, cx)))
        } else {
            line
        };
        Some(line.into_any_element())
    }

    /// The link or code, Continue, and (signed out, on its own page) a way to sign in instead.
    fn enter(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let signed_out = self.session.read(cx).account().is_none();
        let have_account = (signed_out && !self.embedded).then(|| {
            let gap = cx.theme().space.s1;
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(gap)
                .child(secondary(HAVE_ACCOUNT).readable("join-have-account"))
                .child(
                    link("join-sign-in", "Sign in")
                        .standalone(true)
                        .focusable(&self.focus.have_account)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(crate::JoinEvent::SignIn))),
                )
                .into_any_element()
        });
        let parts = [
            FormField::text("join-code", &self.field).into_any_element(),
            button("join-look-up", CONTINUE)
                .variant(if self.embedded {
                    ButtonStyle::Secondary
                } else {
                    ButtonStyle::Primary
                })
                .focusable(&self.focus.look_up)
                .loading(self.model.is_looking_up())
                .on_click(cx.listener(|v, _, _, cx| v.look_up(cx)))
                .into_any_element(),
        ];
        // On its own page, signed in, a way out: on to the first run. Signed out, "Already have
        // an account? Sign in" is that way (one, not both: G133); Esc goes back either way.
        let not_now = (!self.embedded && !signed_out).then(|| {
            button("join-enter-not-now", NOT_NOW)
                .variant(ButtonStyle::Ghost)
                .focusable(&self.focus.not_now)
                .on_click(cx.listener(|v, _, _, cx| v.back(cx)))
                .into_any_element()
        });
        parts
            .into_iter()
            .chain(self.failure(Self::look_up, cx))
            .chain(not_now)
            .chain(have_account)
            .collect()
    }

    /// The invite: the workspace's tile, who invited you, its members and expiry.
    fn invite_card(card_of: &InviteCard, level: usize, cx: &App) -> AnyElement {
        let space = &cx.theme().space;
        // The invite doesn't carry the workspace's id: its name picks the hue.
        let workspace = Person::new(&card_of.workspace, card_of.workspace.clone());
        let about = div()
            .flex()
            .flex_col()
            .gap(space.s1)
            .child(secondary(card_of.from.clone()).readable("join-invite-from"))
            .child(muted(card_of.facts.clone()).readable("join-invite-facts"));
        card("join-invite", format!("Invite to {}", card_of.workspace))
            .header(card_of.workspace.clone())
            .header_detail(card_of.kind)
            .level(level)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space.s3)
                    .child(
                        rail_tile("join-invite-tile", TileKind::Workspace(workspace)).decorative(),
                    )
                    .child(about),
            )
            .into_any_element()
    }

    /// The invite, Accept invite and Not now.
    fn preview(&self, card_of: &InviteCard, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let parts = [
            Self::invite_card(card_of, self.card_level, cx),
            button("join-accept", ACCEPT)
                .variant(ButtonStyle::Primary)
                .focusable(&self.focus.accept)
                .loading(self.model.is_joining())
                .on_click(cx.listener(|v, _, _, cx| v.accept(cx)))
                .into_any_element(),
            button("join-not-now", NOT_NOW)
                .variant(ButtonStyle::Ghost)
                .focusable(&self.focus.not_now)
                .on_click(cx.listener(|v, _, _, cx| v.back(cx)))
                .into_any_element(),
        ];
        parts
            .into_iter()
            .chain(self.failure(Self::accept, cx))
            .collect()
    }

    /// Signed out: an account first, then the join.
    fn account_step(&self, card_of: &InviteCard, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let host = self
            .session
            .read(cx)
            .identity_host()
            .unwrap_or(SIGN_IN_PAGE)
            .to_owned();
        vec![
            Self::invite_card(card_of, self.card_level, cx),
            secondary(invite::account_about(&host))
                .readable("join-account-about")
                .into_any_element(),
            button("join-create-account", "Create an account")
                .variant(ButtonStyle::Primary)
                .icon_after(Icon::ExternalLink)
                .focusable(&self.focus.create)
                .on_click(cx.listener(|v, _, _, cx| v.account(Way::CreateAccount, cx)))
                .into_any_element(),
            button("join-account-sign-in", "Sign in")
                .variant(ButtonStyle::Secondary)
                .icon_after(Icon::ExternalLink)
                .focusable(&self.focus.sign_in)
                .on_click(cx.listener(|v, _, _, cx| v.account(Way::SignIn, cx)))
                .into_any_element(),
            muted(THEN_IN).readable("join-then-in").into_any_element(),
            button("join-account-not-now", NOT_NOW)
                .variant(ButtonStyle::Ghost)
                .focusable(&self.focus.not_now)
                .on_click(cx.listener(|v, _, _, cx| v.back(cx)))
                .into_any_element(),
        ]
    }

    fn parts(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match (self.model.phase(), self.model.card().cloned()) {
            (JoinPhase::Preview, Some(card_of)) => self.preview(&card_of, cx),
            (JoinPhase::Account, Some(card_of)) => self.account_step(&card_of, cx),
            _ => self.enter(cx),
        }
    }
}

impl Render for JoinScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(JOIN_VIEW, cx);
        if std::mem::take(&mut self.refocus) {
            let first = self.first_focus(cx);
            cx.defer_in(window, move |_, window, cx| window.focus(&first, cx));
        }
        let parts = self.parts(cx);
        let root = div()
            .id("join")
            .on_action(cx.listener(|v, _: &Dismiss, _, cx| v.back(cx)));
        if self.embedded {
            let gap = cx.theme().space.s4;
            return root
                .flex()
                .flex_col()
                .gap(gap)
                .children(parts)
                .into_any_element();
        }
        let (title, intro) = self.titles(cx);
        root.size_full()
            .child(
                page_body("join-page")
                    .kind(PageKind::Onboarding)
                    .child(headline("join-title", title).intro(intro))
                    .children(parts),
            )
            .into_any_element()
    }
}
