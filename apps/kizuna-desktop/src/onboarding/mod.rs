//! Onboarding (docs/04 §9.10, §9.11): the server picker, then signing in through the browser
//! (V2.1); then, from `kizuna_feature_onboarding` (S19, V4.12), choosing a username (a new
//! account, once), joining by invite (from the sign-in's "Join with an invite", or an invite
//! accepted before signing in) and the first run (create or join a workspace). It shows when
//! the app talks to a real server and nobody is signed in: at the first launch, after signing
//! out, and when the server ends the session (then at the sign-in, saying why); and after a
//! sign-in, for the steps a new account still has.
//!
//! The order after the browser sign-in ([`Onboarding::after_sign_in`]): the username, if not
//! chosen yet; then an invite accepted before signing in is joined; someone whose workspaces
//! are known to be none gets the first run; anyone else goes to the main window (which shows
//! Get started in its main pane if the list, not in yet, comes back empty, G80). The first
//! run's Not now goes to the main window too, and its Browse communities to Discover there.
//! Signed in, the join's Not now (or a refused invite left behind) leads on the same way,
//! never back to the sign-in; the menu's Sign Out works in every signed-in step, and a session
//! the server no longer takes ends at the sign-in saying why ([`OnboardingEvent::SignedOut`]).
//! An invite link opened from outside the app shows the join step at its code
//! ([`Onboarding::open_link`], G78).

mod servers;
mod sign_in;
mod sign_in_view;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render,
    SharedString, Subscription, Window,
};
use kizuna_client_host_native::sign_in::Flow;
use kizuna_client_view::onboarding::{InviteCard, LinkOpened, Need};
use kizuna_feature_onboarding::{
    FirstRunEvent, FirstRunScreen, JoinEvent, JoinScreen, UsernameEvent, UsernameScreen, Way,
};
use kizuna_feature_workspaces::{NewWorkspaceEvent, NewWorkspaceScreen};
use kizuna_session::{Session, StoredSession, WorkspaceId};

pub use servers::{NOT_AN_ADDRESS, NOT_AN_ADDRESS_DEV, PickerEvent, ServerPicker, server_address};
pub use sign_in::{Phase, SignIn, SignInEvent};

/// Where onboarding starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Servers,
    SignIn,
    /// Choose your username (signed in, not chosen yet).
    Username,
    /// Join by invite (signed out, from the sign-in).
    Join,
    /// Get started (signed in, no workspace).
    FirstRun,
}

/// What onboarding tells the window.
#[derive(Debug, Clone)]
pub enum OnboardingEvent {
    /// Signed in through the browser: keep this session, then ask
    /// [`Onboarding::after_sign_in`] what comes next.
    SignedIn(StoredSession),
    /// Done: open the main window (at this workspace, made or joined here).
    Finished(Option<WorkspaceId>),
    /// The first run's Browse communities: open the main window at Discover (G73).
    Discover,
    /// The server no longer takes the session (or the account is turned off): end it here and
    /// show the sign-in saying `notice`.
    SignedOut { notice: SharedString },
}

/// A step made: what shows, where keys start, what it is heard saying.
type Built = (Shown, FocusHandle, Vec<Subscription>);

enum Shown {
    Servers(Entity<ServerPicker>),
    SignIn(Entity<SignIn>),
    Username(Entity<UsernameScreen>),
    Join(Entity<JoinScreen>),
    FirstRun(Entity<FirstRunScreen>),
}

/// Onboarding against the server at `base`.
pub struct Onboarding {
    base: String,
    device_id: Option<String>,
    /// Where the server's people sign in, once known (the picker's check, or the session's).
    host: Option<SharedString>,
    /// The app's session (the steps after signing in need it).
    session: Option<Entity<Session>>,
    /// An invite accepted before signing in: joined once signed in.
    pending: Option<InviteCard>,
    /// An invite link opened while the username shows: its join comes next.
    link: Option<LinkOpened>,
    shown: Shown,
    _events: Vec<Subscription>,
}

impl EventEmitter<OnboardingEvent> for Onboarding {}

impl Onboarding {
    /// Onboarding against `base` at `step` (`device_id`: this device's id there, from an earlier
    /// sign-in; `notice`: why the last session ended), its first control focused. Without a
    /// session only the picker and the sign-in show.
    pub fn new(
        base: String,
        device_id: Option<String>,
        step: Step,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::start((base, device_id, None), None, step, notice, window, cx)
    }

    /// Onboarding on the app's `session` (its server and device), at `step`.
    pub fn for_session(
        session: Entity<Session>,
        step: Step,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (base, device_id, host) = {
            let s = session.read(cx);
            let host = s.identity_host().map(|h| SharedString::from(h.to_owned()));
            (
                s.base_url().unwrap_or_default().to_owned(),
                s.device_id(),
                host,
            )
        };
        let server = (base, device_id, host);
        Self::start(server, Some(session), step, notice, window, cx)
    }

    /// Onboarding at `server` (its address, this device's id there, where its people sign in).
    fn start(
        (base, device_id, host): (String, Option<String>, Option<SharedString>),
        session: Option<Entity<Session>>,
        step: Step,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let built = match (step, &session) {
            (Step::Servers, _) => Self::build_servers(&base, window, cx),
            (Step::Username, Some(session)) => Self::build_username(session, window, cx),
            (Step::Join, Some(session)) => {
                let view = cx.new(|cx| JoinScreen::new(session.clone(), false, cx));
                Self::build_join(view, window, cx)
            }
            (Step::FirstRun, Some(session)) => Self::build_first_run(session, cx),
            _ => {
                let host = host.clone();
                Self::build_sign_in(&base, device_id.clone(), host, notice, window, cx).0
            }
        };
        let (shown, first, events) = built;
        window.focus(&first, cx);
        Self {
            base,
            device_id,
            host,
            session,
            pending: None,
            link: None,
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
            Shown::Username(_) => Step::Username,
            Shown::Join(_) => Step::Join,
            Shown::FirstRun(_) => Step::FirstRun,
        }
    }

    /// The sign-in screen, while it shows.
    #[must_use]
    pub fn sign_in_view(&self) -> Option<Entity<SignIn>> {
        match &self.shown {
            Shown::SignIn(view) => Some(view.clone()),
            _ => None,
        }
    }

    /// The server picker, while it shows.
    #[must_use]
    pub fn servers_view(&self) -> Option<Entity<ServerPicker>> {
        match &self.shown {
            Shown::Servers(view) => Some(view.clone()),
            _ => None,
        }
    }

    /// The join screen, while it shows.
    #[must_use]
    pub fn join_view(&self) -> Option<Entity<JoinScreen>> {
        match &self.shown {
            Shown::Join(view) => Some(view.clone()),
            _ => None,
        }
    }

    /// The first run, while it shows.
    #[must_use]
    pub fn first_run_view(&self) -> Option<Entity<FirstRunScreen>> {
        match &self.shown {
            Shown::FirstRun(view) => Some(view.clone()),
            _ => None,
        }
    }

    /// An invite link opened from outside the app (G78): the join screen, at that code (or
    /// saying whose server the link is for). Signed out, the join step works as from the
    /// sign-in's "Join with an invite"; the steps before a session (the picker) keep it for
    /// when the join can show. Returns false when it can't show here (no session yet).
    pub fn open_link(
        &mut self,
        link: LinkOpened,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(session) = self.session.clone() else {
            return false;
        };
        if matches!(self.shown, Shown::Username(_)) {
            // The username comes first: the link waits for it.
            self.link = Some(link);
            return true;
        }
        let view = match &self.shown {
            Shown::Join(view) => view.clone(),
            _ => {
                let view = cx.new(|cx| JoinScreen::new(session, false, cx));
                self.show_join(view.clone(), window, cx);
                view
            }
        };
        view.update(cx, |join, cx| join.open_link(link, cx));
        true
    }

    /// The session kept the person who just signed in: the next step, if any (false: none,
    /// the main window opens).
    pub fn after_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session.clone() else {
            return false;
        };
        let confirmed = session
            .read(cx)
            .account()
            .is_some_and(|a| a.principal.username_confirmed);
        if !confirmed {
            self.username(window, cx);
            return true;
        }
        self.join_pending(window, cx)
    }

    /// An invite accepted before signing in: joined now (true), else nothing to join.
    fn join_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (Some(session), Some(card)) = (self.session.clone(), self.pending.take()) else {
            return false;
        };
        let view = cx.new(|cx| JoinScreen::joining(session, card, cx));
        self.show_join(view, window, cx);
        true
    }

    fn servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let built = Self::build_servers(&self.base, window, cx);
        self.show(built, window, cx);
    }

    fn build_servers(base: &str, window: &mut Window, cx: &mut Context<Self>) -> Built {
        let base = base.to_owned();
        let view = cx.new(|cx| ServerPicker::new(base, window, cx));
        let first = view.read(cx).first_focus();
        let events = cx.subscribe_in(
            &view,
            window,
            |this, picker, event: &PickerEvent, window, cx| {
                let PickerEvent::Continue = event;
                this.host = picker.read(cx).sign_in_host();
                this.sign_in(None, window, cx);
            },
        );
        (Shown::Servers(view), first, vec![events])
    }

    /// The sign-in (`start`: begin that browser flow at once, for an accepted invite; the page
    /// says the invite waits, through a cancel or a failure too).
    fn sign_in(&mut self, start: Option<Flow>, window: &mut Window, cx: &mut Context<Self>) {
        let device_id = self.device_id.clone();
        let host = self.host.clone();
        let (built, view) = Self::build_sign_in(&self.base, device_id, host, None, window, cx);
        let joining = self
            .pending
            .as_ref()
            .map(|card| SharedString::from(card.workspace.clone()));
        view.update(cx, |v, cx| v.set_joining(joining, cx));
        self.show(built, window, cx);
        if let Some(flow) = start {
            view.update(cx, |v, cx| v.start(flow, window, cx));
        }
    }

    fn build_sign_in(
        base: &str,
        device_id: Option<String>,
        host: Option<SharedString>,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Built, Entity<SignIn>) {
        let base = base.to_owned();
        let view = cx.new(|cx| SignIn::new(base, host, device_id, notice, cx));
        let events =
            cx.subscribe_in(
                &view,
                window,
                |this, _, event: &SignInEvent, window, cx| match event {
                    SignInEvent::SignedIn(account) => {
                        cx.emit(OnboardingEvent::SignedIn(account.clone()));
                    }
                    SignInEvent::Back => {
                        this.pending = None;
                        this.servers(window, cx);
                    }
                    SignInEvent::Join => this.join(window, cx),
                },
            );
        let first = view.read(cx).first_focus();
        ((Shown::SignIn(view.clone()), first, vec![events]), view)
    }

    fn username(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return self.sign_in(None, window, cx);
        };
        let built = Self::build_username(&session, window, cx);
        self.show(built, window, cx);
    }

    fn build_username(
        session: &Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Built {
        let session = session.clone();
        let view = cx.new(|cx| UsernameScreen::new(session, cx));
        let events = cx.subscribe_in(
            &view,
            window,
            |this, _, event: &UsernameEvent, window, cx| match *event {
                // A new account: an accepted invite is joined; else the first run, unless the
                // person has workspaces already (chosen on another device).
                UsernameEvent::Done => {
                    if let Some(link) = this.link.take() {
                        this.open_link(link, window, cx);
                    } else if !this.join_pending(window, cx) {
                        this.first_run_or_finish(window, cx);
                    }
                }
                UsernameEvent::SignedOut { notice } => {
                    this.pending = None;
                    cx.emit(OnboardingEvent::SignedOut {
                        notice: notice.into(),
                    });
                }
            },
        );
        let first = view.read(cx).first_focus(cx);
        (Shown::Username(view), first, vec![events])
    }

    /// Signed in, nothing left to join: the first run when the person's workspaces are known
    /// to be none, else the main window (which shows Get started if the list, not in yet,
    /// comes back empty).
    fn first_run_or_finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return cx.emit(OnboardingEvent::Finished(None));
        };
        if Need::of(session.read(cx).workspaces()) == Need::FirstRun {
            let built = Self::build_first_run(&session, cx);
            self.show(built, window, cx);
        } else {
            cx.emit(OnboardingEvent::Finished(None));
        }
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return self.sign_in(None, window, cx);
        };
        let view = cx.new(|cx| JoinScreen::new(session, false, cx));
        self.show_join(view, window, cx);
    }

    fn show_join(&mut self, view: Entity<JoinScreen>, window: &mut Window, cx: &mut Context<Self>) {
        let built = Self::build_join(view, window, cx);
        self.show(built, window, cx);
    }

    fn build_join(view: Entity<JoinScreen>, window: &mut Window, cx: &mut Context<Self>) -> Built {
        let events =
            cx.subscribe_in(
                &view,
                window,
                |this, _, event: &JoinEvent, window, cx| match event {
                    JoinEvent::Opened(workspace) => {
                        cx.emit(OnboardingEvent::Finished(Some(*workspace)));
                    }
                    JoinEvent::Account { way, card } => {
                        this.pending = Some(card.clone());
                        let flow = match way {
                            Way::SignIn => Flow::SignIn,
                            Way::CreateAccount => Flow::CreateAccount,
                        };
                        this.sign_in(Some(flow), window, cx);
                    }
                    JoinEvent::SignIn | JoinEvent::Back => {
                        this.pending = None;
                        // Signed in (an invite refused, or not wanted after all): on to the
                        // first run or the main window; signed out, back to the sign-in.
                        let signed_in = this
                            .session
                            .as_ref()
                            .is_some_and(|s| s.read(cx).account().is_some());
                        if signed_in {
                            this.first_run_or_finish(window, cx);
                        } else {
                            this.sign_in(None, window, cx);
                        }
                    }
                },
            );
        let first = view.read(cx).first_focus(cx);
        (Shown::Join(view), first, vec![events])
    }

    fn build_first_run(session: &Entity<Session>, cx: &mut Context<Self>) -> Built {
        let create = {
            let session = session.clone();
            cx.new(|cx| NewWorkspaceScreen::create_only(session, cx))
        };
        let made = cx.subscribe(&create, |_, _, event: &NewWorkspaceEvent, cx| {
            let NewWorkspaceEvent::Opened(workspace) = *event;
            cx.emit(OnboardingEvent::Finished(Some(workspace)));
        });
        let session = session.clone();
        let view = cx.new(|cx| FirstRunScreen::new(session, create.into(), true, cx));
        let joined = cx.subscribe(&view, |_, _, event: &FirstRunEvent, cx| {
            cx.emit(match *event {
                FirstRunEvent::Opened(workspace) => OnboardingEvent::Finished(Some(workspace)),
                FirstRunEvent::Discover => OnboardingEvent::Discover,
                // Not now (G133): the main view, which offers Get started in its place.
                FirstRunEvent::NotNow => OnboardingEvent::Finished(None),
            });
        });
        let first = view.read(cx).first_focus();
        (Shown::FirstRun(view), first, vec![made, joined])
    }

    fn show(&mut self, built: Built, window: &mut Window, cx: &mut Context<Self>) {
        let (shown, first, events) = built;
        window.focus(&first, cx);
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
            Shown::Username(view) => view.read(cx).first_focus(cx),
            Shown::Join(view) => view.read(cx).first_focus(cx),
            Shown::FirstRun(view) => view.read(cx).first_focus(),
        }
    }
}

impl Render for Onboarding {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match &self.shown {
            Shown::Servers(view) => view.clone().into_any_element(),
            Shown::SignIn(view) => view.clone().into_any_element(),
            Shown::Username(view) => view.clone().into_any_element(),
            Shown::Join(view) => view.clone().into_any_element(),
            Shown::FirstRun(view) => view.clone().into_any_element(),
        }
    }
}
