//! Onboarding (docs/04 §9.10, §9.11): the server picker, then signing in through the browser.
//! It shows when the app talks to a real server and nobody is signed in: at the first launch,
//! after signing out, and when the server ends the session (then at the sign-in, saying why).
//!
//! Choosing a username, joining by invite and the first run come with the work that needs them
//! (V4.12); until then a new account goes straight on to the main window.

mod servers;
mod sign_in;
mod sign_in_view;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render,
    SharedString, Subscription, Window,
};
use kizuna_session::StoredSession;

pub use servers::{NOT_AN_ADDRESS, NOT_AN_ADDRESS_DEV, PickerEvent, ServerPicker, server_address};
pub use sign_in::{Phase, SignIn, SignInEvent};

/// Where onboarding starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Servers,
    SignIn,
}

/// What onboarding tells the window.
#[derive(Debug, Clone)]
pub enum OnboardingEvent {
    /// Signed in: keep this session and open the main window.
    SignedIn(StoredSession),
}

enum Shown {
    Servers(Entity<ServerPicker>),
    SignIn(Entity<SignIn>),
}

/// Onboarding against the server at `base`.
pub struct Onboarding {
    base: String,
    device_id: Option<String>,
    shown: Shown,
    _events: Subscription,
}

impl EventEmitter<OnboardingEvent> for Onboarding {}

impl Onboarding {
    /// Onboarding against `base` at `step` (`device_id`: this device's id there, from an earlier
    /// sign-in; `notice`: why the last session ended), its first control focused.
    pub fn new(
        base: String,
        device_id: Option<String>,
        step: Step,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (shown, events) = match step {
            Step::Servers => Self::servers(&base, window, cx),
            Step::SignIn => Self::sign_in(&base, None, device_id.clone(), notice, window, cx),
        };
        Self {
            base,
            device_id,
            shown,
            _events: events,
        }
    }

    /// The step showing.
    #[must_use]
    pub const fn step(&self) -> Step {
        match self.shown {
            Shown::Servers(_) => Step::Servers,
            Shown::SignIn(_) => Step::SignIn,
        }
    }

    /// The sign-in screen, while it shows.
    #[must_use]
    pub fn sign_in_view(&self) -> Option<Entity<SignIn>> {
        match &self.shown {
            Shown::SignIn(view) => Some(view.clone()),
            Shown::Servers(_) => None,
        }
    }

    /// The server picker, while it shows.
    #[must_use]
    pub fn servers_view(&self) -> Option<Entity<ServerPicker>> {
        match &self.shown {
            Shown::Servers(view) => Some(view.clone()),
            Shown::SignIn(_) => None,
        }
    }

    fn servers(base: &str, window: &mut Window, cx: &mut Context<Self>) -> (Shown, Subscription) {
        let view = cx.new(|cx| ServerPicker::new(base.to_owned(), window, cx));
        let first = view.read(cx).first_focus();
        window.focus(&first, cx);
        let events = cx.subscribe_in(
            &view,
            window,
            |this, picker, event: &PickerEvent, window, cx| {
                let PickerEvent::Continue = event;
                let host = picker.read(cx).sign_in_host();
                let device_id = this.device_id.clone();
                let (shown, events) = Self::sign_in(&this.base, host, device_id, None, window, cx);
                this.show(shown, events, cx);
            },
        );
        (Shown::Servers(view), events)
    }

    fn sign_in(
        base: &str,
        host: Option<SharedString>,
        device_id: Option<String>,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Shown, Subscription) {
        let view = cx.new(|cx| SignIn::new(base.to_owned(), host, device_id, notice, cx));
        let first = view.read(cx).first_focus();
        window.focus(&first, cx);
        let events =
            cx.subscribe_in(
                &view,
                window,
                |this, _, event: &SignInEvent, window, cx| match event {
                    SignInEvent::SignedIn(account) => {
                        cx.emit(OnboardingEvent::SignedIn(account.clone()));
                    }
                    SignInEvent::Back => {
                        let (shown, events) = Self::servers(&this.base, window, cx);
                        this.show(shown, events, cx);
                    }
                },
            );
        (Shown::SignIn(view), events)
    }

    fn show(&mut self, shown: Shown, events: Subscription, cx: &mut Context<Self>) {
        self.shown = shown;
        self._events = events;
        cx.notify();
    }
}

impl Focusable for Onboarding {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        match &self.shown {
            Shown::Servers(view) => view.read(cx).first_focus(),
            Shown::SignIn(view) => view.read(cx).first_focus(),
        }
    }
}

impl Render for Onboarding {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match &self.shown {
            Shown::Servers(view) => view.clone().into_any_element(),
            Shown::SignIn(view) => view.clone().into_any_element(),
        }
    }
}
