//! The main window's root (slice 1.10): onboarding until someone is signed
//! in, then the shell; signing out goes back to onboarding.
//!
//! At start (slice 1.12) the launch screen ([`crate::launch`]) covers the
//! window while the app gets ready: the session is restored, the connection
//! comes up (signed in), and the first screen is built behind it (built, not
//! drawn, so screen readers meet only the launch screen); then it fades out
//! over that screen. Retry and Work offline come from it.
//!
//! When the server says this build is too old (slice 2.2), "Update Kizuna"
//! ([`crate::update`]) replaces everything in the window.
//!
//! Adding a workspace from the rail shows onboarding's "create or join"
//! screen in place of the shell (a page): done adds it, Esc goes back.
//!
//! Live (slice 3.1): the app starts signed in when the keychain kept a
//! session for its server, else at onboarding. When the server ends the
//! session (expired, signed out elsewhere, account turned off) the window
//! goes back to sign-in and says why; Sign out ends it here and there.
//!
//! Mock: the app starts signed in (as the made-up Ada Okafor) so the shell
//! is one keystroke away; `--onboarding` starts signed out.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render,
    Subscription, Task, Window,
};
use kizuna_client_core::prefs::Prefs;
use kizuna_feature_onboarding::{Onboarding, OnboardingEvent, Step};
use kizuna_session::{Network, SessionEvent, SignedOutReason, Simulation, Status};
use kizuna_ui_kit::focus::FocusReturn;

#[cfg(feature = "dev-tools")]
use crate::dev::{
    GoToScreen, ReplayLaunchNormal, ReplayLaunchOffline, ReplayLaunchSlow, ReplayLaunchStuck,
    ScreenPicker, ScreenPickerEvent,
};
use crate::launch::{self, LaunchEvent, LaunchScreen, Outcome, Step as LaunchStep};
use crate::shell::{ShellEvent, ShellView};
use crate::update::{UpdateNotice, UpdateScreen};
use gpui::InteractiveElement as _;
use gpui::{ParentElement as _, Styled as _, div};
use kizuna_ui_kit::overlay::{Dialog, Slot};
#[cfg(feature = "dev-tools")]
use kizuna_ui_kit::overlay::{Kind, Shape};

enum Stage {
    /// Nothing yet: the launch screen is building the first screen.
    Blank,
    Onboarding(Entity<Onboarding>),
    Shell(Entity<ShellView>),
}

/// The launch screen over the window, and the step it is waiting on.
struct Launch {
    view: Entity<LaunchScreen>,
    signed_in: bool,
    outcome: Outcome,
    _events: Subscription,
    /// Waiting for the connection.
    _wait: Option<Subscription>,
    /// A delay: the simulated slow connection, the rest of the intro, the exit.
    _timer: Option<Task<()>>,
}

/// A page over the shell, and what to focus when it closes.
struct Page {
    view: Entity<Onboarding>,
    back: FocusReturn,
    _events: Subscription,
}

pub struct AppView {
    stage: Stage,
    page: Option<Page>,
    /// The Developer menu's "Go to a screen".
    picker: Slot<Dialog>,
    prefs: Option<Prefs>,
    launch: Option<Launch>,
    /// "Update Kizuna", over everything, once the server asked for it.
    update: Option<Entity<UpdateScreen>>,
    /// Focus while nothing is built yet.
    blank_focus: FocusHandle,
    _stage_events: Option<Subscription>,
    /// The live connection's "update required" (slice 2.3).
    _session_events: Option<Subscription>,
}

impl AppView {
    /// Signed in (the shell), or at the start of onboarding, at once (no
    /// launch screen: tests, and screens opened directly).
    pub fn new(
        prefs: Option<Prefs>,
        signed_in: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::blank(prefs, cx);
        let (stage, events) = view.first_stage(signed_in, window, cx);
        view.stage = stage;
        view._stage_events = Some(events);
        view
    }

    /// The launch screen, then the shell (signed in) or onboarding once the
    /// app is ready (the app's start).
    pub fn launching(
        prefs: Option<Prefs>,
        signed_in: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::blank(prefs, cx);
        view._session_events = kizuna_session::session(cx).map(|session| {
            cx.subscribe_in(
                &session,
                window,
                |app, _, event: &SessionEvent, window, cx| match event {
                    SessionEvent::UpdateRequired {
                        min_client_version,
                        release_url,
                    } => {
                        let notice = UpdateNotice::required(min_client_version, release_url);
                        app.require_update(notice, window, cx);
                    }
                    SessionEvent::SignedOut(reason) => app.session_ended(*reason, window, cx),
                    _ => {}
                },
            )
        });
        view.start_launch(signed_in, launch::outcome(cx), window, cx);
        view
    }

    fn blank(prefs: Option<Prefs>, cx: &mut Context<Self>) -> Self {
        Self {
            stage: Stage::Blank,
            page: None,
            picker: Slot::default(),
            prefs,
            launch: None,
            update: None,
            blank_focus: cx.focus_handle(),
            _stage_events: None,
            _session_events: None,
        }
    }

    fn first_stage(
        &self,
        signed_in: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stage, Subscription) {
        if signed_in {
            Self::shell(self.prefs.clone(), window, cx)
        } else {
            Self::onboarding(Step::ServerPicker, window, cx)
        }
    }

    // ── launch (slice 1.12) ─────────────────────────────────────────────────

    /// Covers the window with the launch screen and starts its steps.
    fn start_launch(
        &mut self,
        signed_in: bool,
        outcome: Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.new(|cx| LaunchScreen::new(window, cx));
        self.cover(view, signed_in, outcome, window, cx);
        self.launch_session(cx);
        self.launch_after_session(window, cx);
    }

    fn cover(
        &mut self,
        view: Entity<LaunchScreen>,
        signed_in: bool,
        outcome: Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let events =
            cx.subscribe_in(
                &view,
                window,
                |app, _, event: &LaunchEvent, window, cx| match event {
                    LaunchEvent::Retry => app.launch_retry(window, cx),
                    LaunchEvent::WorkOffline => app.launch_workspaces(window, cx),
                },
            );
        window.focus(&view.focus_handle(cx), cx);
        self.page = None;
        self.launch = Some(Launch {
            view,
            signed_in,
            outcome,
            _events: events,
            _wait: None,
            _timer: None,
        });
        cx.notify();
    }

    /// The launch screen, if it is showing.
    #[must_use]
    pub fn launch_view(&self) -> Option<Entity<LaunchScreen>> {
        self.launch.as_ref().map(|l| l.view.clone())
    }

    /// Who was signed in on this device. Mock: known at start; live (slice
    /// 3.1) this is the kizuna session kept in the keychain.
    fn launch_session(&mut self, cx: &mut Context<Self>) {
        let Some(launch) = &self.launch else { return };
        launch.view.update(cx, |v, cx| {
            v.begin(LaunchStep::Session, cx);
            v.finish(LaunchStep::Session, cx);
        });
    }

    fn launch_after_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.launch {
            Some(l) if l.signed_in => self.launch_connect(window, cx),
            Some(_) => self.launch_workspaces(window, cx),
            None => {}
        }
    }

    /// The connection is up, or there is no network (the app opens on what
    /// this device saved, and says it is offline).
    fn connection_settled(cx: &App) -> bool {
        matches!(
            kizuna_session::status(cx),
            Status::Connected { .. } | Status::Offline
        )
    }

    /// Waits for the connection (signed in only: onboarding needs none).
    fn launch_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch._wait = None;
        launch._timer = None;
        let outcome = launch.outcome;
        launch
            .view
            .update(cx, |v, cx| v.begin(LaunchStep::Connect, cx));
        match outcome {
            // Never answers: the screen offers a way out after 5 s.
            Outcome::Stuck => return,
            Outcome::Offline => {
                if let Some(session) = kizuna_session::session(cx) {
                    session.update(cx, |s, cx| {
                        s.simulate(Simulation::Network(Network::Offline), cx);
                    });
                }
            }
            Outcome::Normal | Outcome::Slow => {}
        }
        if Self::connection_settled(cx) {
            self.launch_connected(window, cx);
            return;
        }
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let wait = cx.subscribe_in(
            &session,
            window,
            |app, _, event: &SessionEvent, window, cx| {
                if matches!(event, SessionEvent::Status(_)) && Self::connection_settled(cx) {
                    app.launch_connected(window, cx);
                }
            },
        );
        if let Some(launch) = &mut self.launch {
            launch._wait = Some(wait);
        }
    }

    fn launch_connected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch._wait = None;
        if launch.outcome != Outcome::Slow {
            self.launch_connect_done(window, cx);
            return;
        }
        launch._timer = Some(cx.spawn_in(window, async move |app, cx| {
            cx.background_executor().timer(launch::SLOW_EXTRA).await;
            let _ = app.update_in(cx, |app, window, cx| app.launch_connect_done(window, cx));
        }));
    }

    fn launch_connect_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &self.launch else { return };
        launch
            .view
            .update(cx, |v, cx| v.finish(LaunchStep::Connect, cx));
        self.launch_workspaces(window, cx);
    }

    /// Retry: the step taking long, again, with what Developer → Replay
    /// launch now says the connection does.
    fn launch_retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch.outcome = launch::outcome(cx);
        // A live connection waiting to try again tries now.
        if let Some(session) = kizuna_session::session(cx) {
            session.update(cx, |s, cx| s.retry_now(cx));
        }
        let Some(launch) = &self.launch else { return };
        let step = launch.view.read(cx).current().map(|r| r.step);
        match step {
            Some(LaunchStep::Connect) => self.launch_connect(window, cx),
            Some(LaunchStep::Session) => {
                self.launch_session(cx);
                self.launch_after_session(window, cx);
            }
            // The workspace list, asked for again.
            Some(LaunchStep::Workspaces) => {
                if let Some(session) = kizuna_session::session(cx) {
                    session.update(cx, |s, cx| s.refresh_workspaces(cx));
                }
            }
            None => {}
        }
    }

    /// Builds the first screen behind the launch screen (also Work offline:
    /// the connection keeps trying, and screens say they are reconnecting).
    fn launch_workspaces(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        let view = launch.view.clone();
        if view.read(cx).reached(LaunchStep::Workspaces) {
            // Work offline while the list is on its way: open with what
            // there is (it arrives when the server answers).
            if view
                .read(cx)
                .current()
                .is_some_and(|r| r.step == LaunchStep::Workspaces)
            {
                self.launch_workspaces_done(window, cx);
            }
            return;
        }
        launch._wait = None;
        launch._timer = None;
        let signed_in = launch.signed_in;
        if let Some(waiting) = view.read(cx).current().map(|r| r.step) {
            // Work offline: the step being waited on is left behind.
            view.update(cx, |v, cx| v.finish(waiting, cx));
        }
        view.update(cx, |v, cx| v.begin(LaunchStep::Workspaces, cx));
        let (stage, events) = self.first_stage(signed_in, window, cx);
        self.stage = stage;
        self._stage_events = Some(events);
        // Keys stay with the launch screen until it has gone.
        window.focus(&view.focus_handle(cx), cx);
        // On a live server the person's workspaces are on their way: the
        // first screen opens on them, not on the samples a moment before.
        if let Some(session) = Self::workspaces_on_their_way(cx) {
            let wait = cx.subscribe_in(
                &session,
                window,
                |app, _, event: &SessionEvent, window, cx| {
                    if matches!(event, SessionEvent::Workspaces | SessionEvent::SignedOut(_)) {
                        app.launch_workspaces_done(window, cx);
                    }
                },
            );
            if let Some(launch) = &mut self.launch {
                launch._wait = Some(wait);
            }
            return;
        }
        self.launch_workspaces_done(window, cx);
    }

    /// The live session asked for the person's workspaces and hasn't heard.
    fn workspaces_on_their_way(cx: &App) -> Option<Entity<kizuna_session::Session>> {
        let session = kizuna_session::session(cx)?;
        let s = session.read(cx);
        let w = s.workspaces();
        let waiting = s.is_live() && s.account().is_some() && w.fetching() && !w.loaded();
        waiting.then(|| session.clone())
    }

    fn launch_workspaces_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch._wait = None;
        let view = launch.view.clone();
        view.update(cx, |v, cx| v.finish(LaunchStep::Workspaces, cx));
        window.focus(&view.focus_handle(cx), cx);
        self.launch_ready(window, cx);
    }

    /// Lets the intro finish, fades the launch screen out, then hands over.
    fn launch_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        let view = launch.view.clone();
        let left = launch::intro_left(view.read(cx).elapsed(cx));
        launch._timer = Some(cx.spawn_in(window, async move |app, cx| {
            if !left.is_zero() {
                cx.background_executor().timer(left).await;
            }
            view.update(cx, |v, cx| v.leave(cx));
            // The screen behind joins the render (and the a11y tree) now.
            let _ = app.update(cx, |_, cx| cx.notify());
            cx.background_executor().timer(launch::EXIT).await;
            let _ = app.update_in(cx, |app, window, cx| app.end_launch(window, cx));
        }));
    }

    /// Removes the launch screen; the shell takes the keys.
    fn end_launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.launch.take().is_none() {
            return;
        }
        // Onboarding focuses its own first control as it draws.
        if let Stage::Shell(shell) = &self.stage {
            let root = shell.read(cx).root_focus().clone();
            window.focus(&root, cx);
        }
        cx.notify();
    }

    /// The server won't accept this build: "Update Kizuna" replaces the
    /// window's content (the launch screen, onboarding or the shell).
    pub fn require_update(
        &mut self,
        notice: UpdateNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.new(|cx| UpdateScreen::new(notice, cx));
        window.focus(&view.read(cx).first_focus().clone(), cx);
        self.launch = None;
        self.page = None;
        self.picker.close(window, cx);
        self.update = Some(view);
        cx.notify();
    }

    /// "Update Kizuna", if it is showing.
    #[must_use]
    pub fn update_view(&self) -> Option<Entity<UpdateScreen>> {
        self.update.clone()
    }

    /// Developer → Replay launch: the launch screen again, from the start,
    /// with `outcome` (signed in as now).
    pub fn replay_launch(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        launch::set_outcome(outcome, cx);
        let signed_in = !matches!(self.stage, Stage::Onboarding(_));
        self.stage = Stage::Blank;
        self._stage_events = None;
        self.start_launch(signed_in, outcome, window, cx);
    }

    /// The launch screen held at "Taking longer than usual" over the shell
    /// (Go to a screen, snapshot tests). Retry starts a real launch.
    fn hold_launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(LaunchScreen::held);
        self.cover(view, true, Outcome::Stuck, window, cx);
    }

    fn shell(
        prefs: Option<Prefs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stage, Subscription) {
        let shell = cx.new(|cx| ShellView::new(prefs, window, cx));
        let events =
            cx.subscribe_in(
                &shell,
                window,
                |view, _, event: &ShellEvent, window, cx| match event {
                    ShellEvent::SignOut => {
                        // Live: forgets the session here and ends it at the server.
                        if let Some(session) = kizuna_session::session(cx) {
                            session.update(cx, |s, cx| s.sign_out(cx));
                        }
                        view.forget_account();
                        view.show_onboarding(Step::ServerPicker, window, cx);
                    }
                    ShellEvent::AddWorkspace => view.add_workspace(window, cx),
                    ShellEvent::GoToScreen => {
                        #[cfg(feature = "dev-tools")]
                        view.open_screen_picker(window, cx);
                    }
                },
            );
        let root = shell.read(cx).root_focus().clone();
        window.focus(&root, cx);
        (Stage::Shell(shell), events)
    }

    fn onboarding(
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stage, Subscription) {
        let onboarding = cx.new(|cx| Onboarding::at(step, window, cx));
        let events = cx.subscribe_in(
            &onboarding,
            window,
            |view, _, event: &OnboardingEvent, window, cx| match event {
                OnboardingEvent::Done { workspace, id } => {
                    let shell = view.show_shell(window, cx);
                    // A real workspace (made, or one the person was already
                    // in) opens; the simulation opens as it always has.
                    if id.is_some() {
                        shell.update(cx, |s, cx| {
                            s.add_workspace(workspace, id.as_deref(), window, cx);
                        });
                    }
                }
                OnboardingEvent::Cancel => {
                    view.show_shell(window, cx);
                }
            },
        );
        (Stage::Onboarding(onboarding), events)
    }

    /// "Add a workspace" (from the rail): create or join, over the shell.
    pub fn add_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| Onboarding::adding_workspace(window, cx));
        let mut back = FocusReturn::default();
        back.capture(window, cx);
        let events = cx.subscribe_in(
            &view,
            window,
            |app, _, event: &OnboardingEvent, window, cx| {
                let Some(mut page) = app.page.take() else {
                    return;
                };
                if let (OnboardingEvent::Done { workspace, id }, Some(shell)) =
                    (event, app.shell_view())
                {
                    shell.update(cx, |s, cx| {
                        s.add_workspace(workspace, id.as_deref(), window, cx);
                    });
                } else {
                    page.back.restore(window, cx);
                }
                cx.notify();
            },
        );
        self.page = Some(Page {
            view,
            back,
            _events: events,
        });
        cx.notify();
    }

    /// The page over the shell, if one is open.
    #[must_use]
    pub fn page_view(&self) -> Option<Entity<Onboarding>> {
        self.page.as_ref().map(|p| p.view.clone())
    }

    /// Onboarding at `step` (signing out, or the screen list).
    pub fn show_onboarding(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if let Stage::Onboarding(view) = &self.stage {
            view.update(cx, |v, cx| v.go(step, window, cx));
            return;
        }
        let (stage, events) = Self::onboarding(step, window, cx);
        self.page = None;
        self.stage = stage;
        self._stage_events = Some(events);
        cx.notify();
    }

    /// The server ended the session: back to sign-in, saying why (also
    /// while launching: it opens there instead of the shell).
    pub fn session_ended(
        &mut self,
        reason: SignedOutReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.forget_account();
        if self.update.is_some() {
            return;
        }
        if let Some(launch) = &mut self.launch {
            launch.signed_in = false;
            if !launch.view.read(cx).reached(LaunchStep::Workspaces) {
                self.launch_workspaces(window, cx);
            }
        }
        self.show_onboarding(Step::SignIn, window, cx);
        if let Stage::Onboarding(view) = &self.stage {
            view.update(cx, |v, cx| v.session_ended(signed_out_text(reason), cx));
        }
    }

    /// The session ended: what this device kept of the person goes (the
    /// keychain entry goes in `kizuna-session`; what's in memory goes with
    /// the shell).
    fn forget_account(&self) {
        if let Some(prefs) = &self.prefs
            && let Err(err) = prefs.forget_account()
        {
            log::warn!("wiping the account's local state: {err}");
        }
    }

    /// The shell (signed in).
    pub fn show_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<ShellView> {
        if let Stage::Shell(shell) = &self.stage {
            return shell.clone();
        }
        let (stage, events) = Self::shell(self.prefs.clone(), window, cx);
        self.stage = stage;
        self._stage_events = Some(events);
        cx.notify();
        self.shell_view().expect("just opened")
    }

    /// Shows screen `id` of the inventory: an onboarding step, or (signed
    /// in) a screen of the shell. False if there is no such screen.
    pub fn show_screen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.update = None;
        if crate::update::SCREENS.iter().any(|s| s.id == id) {
            self.require_update(UpdateNotice::sample(), window, cx);
            return true;
        }
        if launch::SCREENS.iter().any(|s| s.id == id) {
            if matches!(self.stage, Stage::Blank) {
                self.show_shell(window, cx);
            }
            self.hold_launch(window, cx);
            return true;
        }
        self.launch = None;
        if let Some(step) = Step::ALL.iter().find(|s| s.screen().id == id) {
            self.show_onboarding(*step, window, cx);
            return true;
        }
        self.page = None;
        let shell = self.show_shell(window, cx);
        shell.update(cx, |s, cx| s.show_screen(id, window, cx))
    }

    /// The Developer menu's "Go to a screen": the picker in a dialog;
    /// Enter goes there.
    #[cfg(feature = "dev-tools")]
    pub fn open_screen_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.new(|cx| ScreenPicker::new(window, cx));
        let content = picker.clone();
        self.picker.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.picker,
            move |window, cx| {
                let d = Dialog::new("Go to a screen", Shape::Centre, cx).content(content.clone());
                let field = content.read(cx).focus_handle(cx);
                window.focus(&field, cx);
                d
            },
            window,
            cx,
        );
        let went = cx.subscribe_in(
            &picker,
            window,
            |view, _, e: &ScreenPickerEvent, window, cx| {
                let ScreenPickerEvent::Go(id) = *e;
                view.picker.close(window, cx);
                view.show_screen(id, window, cx);
            },
        );
        self.picker.keep(went);
    }

    /// Whether "Go to a screen" is open.
    #[must_use]
    pub fn screen_picker_open(&self) -> bool {
        self.picker.is_open()
    }

    /// The shell, while signed in.
    #[must_use]
    pub fn shell_view(&self) -> Option<Entity<ShellView>> {
        match &self.stage {
            Stage::Shell(shell) => Some(shell.clone()),
            Stage::Onboarding(_) | Stage::Blank => None,
        }
    }

    /// Onboarding, while signed out.
    #[must_use]
    pub fn onboarding_view(&self) -> Option<Entity<Onboarding>> {
        match &self.stage {
            Stage::Onboarding(view) => Some(view.clone()),
            Stage::Shell(_) | Stage::Blank => None,
        }
    }
}

impl Focusable for AppView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if let Some(update) = &self.update {
            return update.focus_handle(cx);
        }
        if let Some(launch) = &self.launch {
            return launch.view.focus_handle(cx);
        }
        match &self.stage {
            Stage::Blank => self.blank_focus.clone(),
            Stage::Shell(shell) => shell.read(cx).root_focus().clone(),
            Stage::Onboarding(view) => view.focus_handle(cx),
        }
    }
}

impl Render for AppView {
    #[cfg_attr(not(feature = "dev-tools"), allow(unused_variables))]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // While the launch screen covers the window, the first screen is
        // built but not drawn: a screen reader would otherwise reach the
        // whole app behind the loader. It is drawn once the launch screen
        // starts fading out, so the fade reveals it.
        let covered = self
            .launch
            .as_ref()
            .is_some_and(|l| !l.view.read(cx).is_leaving());
        let content = if let Some(update) = &self.update {
            update.clone().into_any_element()
        } else if covered {
            div().size_full().into_any_element()
        } else if let Some(page) = &self.page {
            page.view.clone().into_any_element()
        } else {
            match &self.stage {
                Stage::Shell(shell) => shell.clone().into_any_element(),
                Stage::Onboarding(view) => view.clone().into_any_element(),
                Stage::Blank => div()
                    .track_focus(&self.blank_focus)
                    .size_full()
                    .into_any_element(),
            }
        };
        let root = div().relative().size_full();
        #[cfg(feature = "dev-tools")]
        let root = root
            .on_action(cx.listener(|view, _: &GoToScreen, window, cx| {
                view.open_screen_picker(window, cx);
            }))
            .on_action(cx.listener(|view, _: &ReplayLaunchNormal, window, cx| {
                view.replay_launch(Outcome::Normal, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ReplayLaunchSlow, window, cx| {
                view.replay_launch(Outcome::Slow, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ReplayLaunchStuck, window, cx| {
                view.replay_launch(Outcome::Stuck, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ReplayLaunchOffline, window, cx| {
                view.replay_launch(Outcome::Offline, window, cx);
            }));
        root.child(content)
            .children(self.launch.as_ref().map(|l| l.view.clone()))
            .children(self.picker.render())
    }
}

/// Why the person has to sign in again, in plain words.
#[must_use]
pub fn signed_out_text(reason: SignedOutReason) -> &'static str {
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
