//! The main pane's content until the channel screen (S4) takes it: who is signed in (or that
//! this is the sample) over a line saying messages open here next, or, for a place whose screen
//! isn't built, what it will do (docs/04 §9.8). Under it: a note said once ("This device
//! couldn't keep you signed in…"), a change the server refused (the appearance menu's, as C17
//! says: Retry once any wait the server named is over, counting down until then; "Sign in" when
//! the server took no session for it), and Sign out.
//!
//! It redraws when the place or the account changes, never for the connection.

use std::rc::Rc;

use gpui::{ClickEvent, Context, Entity, EventEmitter, FocusHandle, Subscription};
use kizuna_session::{Observed, Session, Topic, observe_topic, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::motion::Wake;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::callout;

use super::names;
use super::nav::{Nav, Place};
use crate::appearance;
use crate::failure::{self, Actions, OnRetry};
use crate::main_view::MainEvent;

/// What a channel shows until its screen is built.
pub const MESSAGES_NEXT: &str = "Messages open here in the next version of this window.";

pub struct MainPane {
    session: Entity<Session>,
    /// Said once, under the headline.
    note: Option<SharedString>,
    place: Option<Place>,
    sign_out: FocusHandle,
    retry: FocusHandle,
    /// Redraws while a refused change counts down to Retry.
    tick: Wake,
    _nav: Subscription,
    _account: Observed,
}

impl EventEmitter<MainEvent> for MainPane {}

impl MainPane {
    pub fn new(
        session: Entity<Session>,
        nav: Entity<Nav>,
        note: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let observing = cx.observe(&nav, |pane: &mut Self, nav, cx| {
            let place = nav.read(cx).place();
            if pane.place != place {
                pane.place = place;
                cx.notify();
            }
        });
        let account = observe_topic(&session, Topic::Account, cx, |_: &mut Self, _, cx| {
            cx.notify();
        });
        let place = nav.read(cx).place();
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            session,
            note,
            place,
            sign_out: stop(cx),
            retry: stop(cx),
            tick: Wake::new(),
            _nav: observing,
            _account: account,
        }
    }

    /// The change the server refused, as C17 says, and a redraw when its countdown moves.
    fn refused(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let refused = appearance::failure(cx)?;
        if let Some(at) = refused.next_change(cx.background_executor().now()) {
            self.tick.at(at, window, cx);
        }
        let retry: OnRetry = Rc::new(|_: &ClickEvent, _: &mut Window, cx: &mut App| {
            appearance::retry(cx);
        });
        let sign_in: OnRetry = Rc::new(cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.emit(MainEvent::SignIn);
        }));
        let actions = Actions {
            retry: Some(retry),
            sign_in: Some(sign_in),
        };
        Some(failure::inline(
            "appearance-failure",
            &refused,
            &self.retry,
            actions,
            cx,
        ))
    }

    /// The headline and the line under it.
    fn words(&self, cx: &App) -> (String, &'static str, bool) {
        let signed_in = self
            .session
            .read(cx)
            .account()
            .map(|a| a.principal.display_name.clone());
        let place = self
            .place
            .and_then(|p| p.coming_soon().map(|soon| (p.title(), soon)));
        match (place, signed_in) {
            (Some((title, soon)), signed_in) => (title.to_owned(), soon, signed_in.is_some()),
            (None, Some(name)) => (format!("Signed in as {name}"), MESSAGES_NEXT, true),
            (None, None) => ("You're using the sample".to_owned(), MESSAGES_NEXT, false),
        }
    }
}

impl Render for MainPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::MAIN_VIEW, cx);
        let (title, intro, signed_in) = self.words(cx);
        // Read out as it appears (it shows once, under the headline).
        let note = self.note.clone().map(|note| {
            let panel = callout("main-note", Tone::Warning, note.clone());
            live(
                div()
                    .id("main-note-live")
                    .role(Role::Status)
                    .aria_label(note)
                    .child(panel),
                Politeness::Polite,
            )
        });
        let refused = self.refused(window, cx);
        let sign_out = signed_in.then(|| {
            button("sign-out", "Sign out")
                .variant(ButtonStyle::Secondary)
                .focusable(&self.sign_out)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(MainEvent::SignOut)))
        });
        div()
            .id(names::MAIN_CONTENT)
            .debug_selector(|| names::MAIN_CONTENT.into())
            .size_full()
            .child(
                page_body("main-page")
                    .kind(PageKind::Onboarding)
                    // Under the header's level-1 title.
                    .child(headline("main-title", title).level(2).intro(intro))
                    .children(note)
                    .children(refused)
                    .children(sign_out),
            )
    }
}
