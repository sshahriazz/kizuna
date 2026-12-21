//! The main window's root view: the launch screen, then onboarding (live, nobody signed in) or
//! the main view; "Update required" over everything once the server asks for it. Screens change
//! with a fade (docs/04 §7.3 row 21). The root view holds keyboard focus while nothing else
//! does, so Tab and the shortcuts always reach the window (K5). Its [`Announcer`] is the
//! window's one live region for what the session says, heard on every screen.

mod announcer;
mod flow;
mod links;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use kizuna_session::{Prefs, Session, SessionEvent, SignedOutReason, StoredSession};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::focus::{on_open, window_root};
use kizuna_ui_kit::motion::Presence;
use kizuna_ui_kit::motion::choreography;
use kizuna_ui_kit::theme;

pub use self::announcer::Announcer;
use crate::launch::LaunchScreen;
use crate::main_view::{MainEvent, MainView};
use crate::onboarding::{Onboarding, OnboardingEvent, Step};
use crate::shell::Place;
use crate::update::{UpdateNotice, UpdateScreen};

/// What the window shows.
pub enum Stage {
    Launch(Entity<LaunchScreen>),
    Onboarding(Entity<Onboarding>),
    Main(Entity<MainView>),
    Update(Entity<UpdateScreen>),
}

pub struct AppView {
    session: Entity<Session>,
    /// What this device keeps of the person ([`Prefs::account`]), wiped before a sign-in.
    prefs: Option<Prefs>,
    stage: Stage,
    /// The launch's progress while it runs ([`flow`]).
    launch: Option<flow::Launching>,
    /// The main view opened before the person's workspaces were in ([`flow`]).
    arriving: bool,
    /// Said once in the main view, kept while onboarding's last steps show.
    note: Option<SharedString>,
    /// An invite link handed to the app, waiting for a screen that can take it ([`links`]).
    link: Option<kizuna_client_view::onboarding::LinkOpened>,
    /// The fade each new screen enters with.
    entrance: Presence,
    root: FocusHandle,
    /// What the session says, heard on every screen.
    announcer: Entity<Announcer>,
    _stage: Option<Subscription>,
    _follow: [Subscription; 3],
}

impl AppView {
    /// The window at launch: the launch screen, then whatever the session calls for.
    pub fn new(
        session: Entity<Session>,
        prefs: Option<Prefs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.subscribe_in(
            &session,
            window,
            |app, _, event: &SessionEvent, window, cx| app.session_event(event, window, cx),
        );
        let root = cx.focus_handle();
        on_open(&root, window, cx);
        let launch = cx.new(LaunchScreen::new);
        let announcer = cx.new(|cx| Announcer::new(&session, cx));
        let mut view = Self {
            session,
            prefs,
            stage: Stage::Launch(launch.clone()),
            launch: None,
            arriving: false,
            note: None,
            link: None,
            entrance: Presence::new(),
            root,
            announcer,
            _stage: None,
            _follow: [
                events,
                theme::observe_system_appearance(window),
                kizuna_ui_kit::a11y::follow(window, cx),
            ],
        };
        view.start_launch(launch, window, cx);
        view
    }

    /// What the window shows.
    #[must_use]
    pub const fn stage(&self) -> &Stage {
        &self.stage
    }

    /// The window's live region for what the session says.
    #[must_use]
    pub const fn announcer(&self) -> &Entity<Announcer> {
        &self.announcer
    }

    fn session_event(&mut self, event: &SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SessionEvent::UpdateRequired {
                min_client_version,
                release_url,
            } => {
                // Always shown: the connection stops trying until it is told to.
                let server = self.session.read(cx).base_url().map(str::to_owned);
                let notice =
                    UpdateNotice::required(min_client_version, release_url, server.as_deref());
                self.require_update(notice, window, cx);
            }
            SessionEvent::SignedOut(reason) => self.session_ended(*reason, window, cx),
            _ => {
                self.launch_heard(event, window, cx);
                self.arrival_heard(event, cx);
            }
        }
    }

    /// The server won't accept this build: "Update required" replaces the window's content.
    pub fn require_update(
        &mut self,
        notice: UpdateNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.launch = None;
        let view = cx.new(|cx| UpdateScreen::new(notice, cx));
        window.focus(&view.focus_handle(cx), cx);
        self.show(Stage::Update(view), None, cx);
    }

    /// The server ended the session: back to signing in, saying why (also while launching:
    /// it opens there instead of the main view). The session already forgot it, and what
    /// this device kept of the person.
    fn session_ended(
        &mut self,
        reason: SignedOutReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.stage, Stage::Update(_)) {
            return;
        }
        if let Some(launch) = self.launch.take() {
            launch.screen.update(cx, |s, _| s.leave());
        }
        self.note = None;
        self.show_onboarding(
            Step::SignIn,
            Some(signed_out_text(reason).into()),
            window,
            cx,
        );
    }

    /// Onboarding at `step` (live: nobody signed in, or a signed-in person's last steps).
    pub fn show_onboarding(
        &mut self,
        step: Step,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.arriving = false;
        let session = self.session.clone();
        let view = cx.new(|cx| Onboarding::for_session(session, step, notice, window, cx));
        let events = cx.subscribe_in(
            &view,
            window,
            |app, onboarding, event: &OnboardingEvent, window, cx| match event {
                OnboardingEvent::SignedIn(account) => {
                    app.signed_in(account.clone(), onboarding, window, cx);
                }
                OnboardingEvent::Finished(workspace) => {
                    let note = app.note.take();
                    app.show_main(note, window, cx);
                    if let (Some(workspace), Stage::Main(shell)) = (workspace, &app.stage) {
                        let (shell, workspace) = (shell.clone(), *workspace);
                        let nav = shell.read(cx).nav().clone();
                        nav.update(cx, |nav, cx| nav.open_workspace(workspace, cx));
                        shell.update(cx, |s, cx| s.arrived(cx));
                    }
                }
                OnboardingEvent::Discover => {
                    let note = app.note.take();
                    app.show_main(note, window, cx);
                    if let Stage::Main(shell) = &app.stage {
                        let nav = shell.read(cx).nav().clone();
                        nav.update(cx, |nav, cx| nav.open(Place::Discover, cx));
                    }
                }
                OnboardingEvent::SignedOut { notice } => {
                    app.end_session(Some(notice.clone()), window, cx);
                }
            },
        );
        self.show(Stage::Onboarding(view), Some(events), cx);
        self.give_link(window, cx);
    }

    /// Signed in through the browser: what an earlier person left on this device goes
    /// (F-C33), the session keeps the account, then onboarding's last steps (the username, an
    /// invite to join, the first run) or the main view.
    fn signed_in(
        &mut self,
        account: StoredSession,
        onboarding: &Entity<Onboarding>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.forget_account();
        let kept = self.session.update(cx, |s, cx| s.sign_in_as(account, cx));
        let note = kept.err().map(|err| {
            log::warn!("keeping the session: {err}");
            SharedString::from(
                "This device couldn't keep you signed in, so you'll sign in again next time.",
            )
        });
        let more = onboarding.update(cx, |o, cx| o.after_sign_in(window, cx));
        if more {
            self.note = note;
        } else {
            self.show_main(note, window, cx);
        }
    }

    /// The main view (signed in, or the sample).
    pub fn show_main(
        &mut self,
        note: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.arriving = flow::workspaces_unknown(&self.session, cx);
        // Said here or not at all: never kept for a later main view.
        self.note = None;
        let session = self.session.clone();
        let view = cx.new(|cx| MainView::new(session, note, window, cx));
        window.focus(&view.focus_handle(cx), cx);
        let events =
            cx.subscribe_in(
                &view,
                window,
                |app, _, event: &MainEvent, window, cx| match event {
                    // Live: forgets the session and this device's state for the person (the
                    // session's own `Prefs`), and ends it at the server. "Sign in" on a failure
                    // the server took no session for does the same: a session it no longer
                    // takes is no use here either.
                    MainEvent::SignOut | MainEvent::SignIn => app.end_session(None, window, cx),
                },
            );
        self.show(Stage::Main(view), Some(events), cx);
        self.give_link(window, cx);
    }

    /// Signs out here (and at the server), then the sign-in, saying `notice` if there is one.
    fn end_session(
        &mut self,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.note = None;
        self.session.update(cx, |s, cx| s.sign_out(cx));
        self.show_onboarding(Step::SignIn, notice, window, cx);
    }

    /// The menu's Sign Out: as the main pane's button and the presence picker's Sign out, when
    /// someone is signed in, on the main view or in onboarding's last steps (the username, an
    /// invite, the first run).
    fn sign_out(&mut self, _: &crate::menus::SignOut, window: &mut Window, cx: &mut Context<Self>) {
        let signed_in = self.session.read(cx).account().is_some();
        if matches!(self.stage, Stage::Main(_) | Stage::Onboarding(_)) && signed_in {
            self.end_session(None, window, cx);
        }
    }

    fn show(&mut self, stage: Stage, events: Option<Subscription>, cx: &mut Context<Self>) {
        // The main view's status bar says how the connection is; the announcer doesn't too.
        let status_bar = matches!(stage, Stage::Main(_));
        self.announcer
            .update(cx, |a, _| a.set_status_bar(status_bar));
        self.stage = stage;
        self._stage = events;
        self.entrance = Presence::new();
        cx.notify();
    }

    /// Wipes what this device kept of the person ([`Prefs::account`]).
    fn forget_account(&self) {
        if let Some(prefs) = &self.prefs
            && let Err(err) = prefs.forget_account()
        {
            log::warn!("wiping the account's local state: {err}");
        }
    }
}

impl Focusable for AppView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown: AnyElement = match &self.stage {
            Stage::Launch(view) => view.clone().into_any_element(),
            Stage::Onboarding(view) => view.clone().into_any_element(),
            Stage::Main(view) => view.clone().into_any_element(),
            Stage::Update(view) => view.clone().into_any_element(),
        };
        let policy = choreography::screen(&cx.theme().motion).presence;
        let opacity = self.entrance.sample(true, &policy, window, cx).opacity();
        let bg = cx.theme().colors.bg_app;
        window_root(
            div().id("app").track_focus(&self.root).size_full().bg(bg),
            cx,
        )
        .on_action(cx.listener(Self::sign_out))
        .child(div().size_full().opacity(opacity).child(shown))
        .child(self.announcer.clone())
    }
}

/// Why the server ended the session, in words (v1's).
#[must_use]
pub const fn signed_out_text(reason: SignedOutReason) -> &'static str {
    match reason {
        SignedOutReason::Expired => {
            "You were signed out because your session expired. Sign in again."
        }
        SignedOutReason::Revoked => "You were signed out from another device. Sign in again.",
        SignedOutReason::AccountDisabled => {
            "Your account is turned off. Ask a workspace admin to turn it back on."
        }
        SignedOutReason::Unknown => "Your session ended. Sign in again.",
    }
}
