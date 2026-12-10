//! What the window shows once the app is ready, until the shell (task S2) replaces it: who is
//! signed in (or that this is the sample), the connection banner while the connection is down,
//! a change the server refused (the appearance menu's, as C17 says: Retry once any wait the
//! server named is over, counting down until then; "Sign in" when the server took no session
//! for it), and Sign out.

use std::rc::Rc;

use gpui::{
    AnyElement, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use kizuna_session::{Observed, ScreenState, Session, Topic, Watch, observe_topic};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::heading::headline;
use kizuna_ui_kit::layout::{PageKind, page_body};
use kizuna_ui_kit::motion::Wake;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::status::{Connection, callout, connection_banner};
use kizuna_ui_kit::theme::Tone;
use kizuna_ui_kit::traits::Clickable as _;

use crate::appearance;
use crate::failure::{self, Actions, OnRetry};

/// What the main view asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainEvent {
    SignOut,
    /// The server took no session for a change ("Sign in" on its failure): sign in again.
    SignIn,
}

pub struct MainView {
    session: gpui::Entity<Session>,
    /// Said once, under the headline ("This device couldn't keep you signed in…").
    note: Option<SharedString>,
    root: FocusHandle,
    reconnect: FocusHandle,
    sign_out: FocusHandle,
    retry: FocusHandle,
    /// Redraws while a refused change counts down to Retry.
    tick: Wake,
    _observed: [Observed; 2],
}

impl EventEmitter<MainEvent> for MainView {}

impl MainView {
    pub fn new(
        session: gpui::Entity<Session>,
        note: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let redraw = |_: &mut Self, _: gpui::Entity<Watch>, cx: &mut Context<Self>| cx.notify();
        let observed = [
            observe_topic(&session, Topic::Connection, cx, redraw),
            observe_topic(&session, Topic::Account, cx, redraw),
        ];
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            session,
            note,
            root: cx.focus_handle(),
            reconnect: stop(cx),
            sign_out: stop(cx),
            retry: stop(cx),
            tick: Wake::new(),
            _observed: observed,
        }
    }

    /// The connection, as the banner shows it.
    fn connection(&self, cx: &gpui::App) -> Connection {
        match self.session.read(cx).screen_state() {
            ScreenState::Offline => Connection::Offline,
            ScreenState::Reconnecting => Connection::Reconnecting,
            _ => Connection::Online,
        }
    }

    /// The change the server refused, as C17 says, and a redraw when its countdown moves.
    fn refused(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let refused = appearance::failure(cx)?;
        if let Some(at) = refused.next_change(cx.background_executor().now()) {
            self.tick.at(at, window, cx);
        }
        let retry: OnRetry = Rc::new(|_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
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
}

impl Focusable for MainView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, signed_in) = {
            let s = self.session.read(cx);
            match s.account() {
                Some(account) => (
                    format!("Signed in as {}", account.principal.display_name),
                    true,
                ),
                None => ("You're using the sample".to_owned(), false),
            }
        };
        let session = self.session.clone();
        let banner = connection_banner("connection", self.connection(cx))
            .focusable(&self.reconnect)
            .on_reconnect(move |_, _, cx| session.update(cx, |s, cx| s.retry_now(cx)));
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
        let bg = cx.theme().colors.bg_app;
        div()
            .id("main")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(banner)
            .child(
                page_body("main-page")
                    .kind(PageKind::Onboarding)
                    .child(
                        headline("main-title", title)
                            .intro("Your workspaces open here in the next version of this window."),
                    )
                    .children(note)
                    .children(refused)
                    .children(sign_out),
            )
    }
}
