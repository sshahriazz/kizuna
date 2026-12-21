//! The launch's steps (ported from v1's slice 1.12, without its Developer outcomes): who was
//! signed in (the session read the keychain as it started), then, for someone signed in (or
//! the sample), the connection and, live, their workspaces; then the first screen. Signed out
//! (live), onboarding needs no connection and opens at once. Signed in with their last state on
//! this device (the session opened it from their local database, O5), the main view opens at
//! once too, on that state, and the connection catches it up behind it: the window never waits
//! for the network.
//!
//! Try again asks the connection to try now (and the workspaces again); Work offline opens the
//! app on what this device saved while the connection keeps trying.
//!
//! Signed in (live), the first screen may be onboarding's last steps (S19): the username, if
//! the person never chose it, or the first run, if their workspaces came back empty. The main
//! view opened before the list was in stays when it comes back empty: its main pane shows Get
//! started (the first run's choices) in place of a channel, and nothing typed is lost (G80).

use gpui::{App, Context, Entity, Focusable as _, Subscription, Window};
use kizuna_client_view::onboarding::Need;
use kizuna_session::{Session, SessionEvent, Status};

use super::AppView;
use crate::launch::{LaunchEvent, LaunchScreen, Step};
use crate::onboarding::Step as OnboardingStep;

/// The launch, while it runs.
pub(super) struct Launching {
    pub screen: Entity<LaunchScreen>,
    /// Signed in (or the sample): the main view opens; else onboarding.
    signed_in: bool,
    /// The session event the launch waits for.
    waiting: Option<Step>,
    _events: Subscription,
}

/// The connection is up, or there is no network or it can't connect (the app opens on what
/// this device saved, and says so).
const fn settled(status: Status) -> bool {
    matches!(
        status,
        Status::Connected { .. } | Status::Offline | Status::Failed
    )
}

impl AppView {
    /// Shows the launch screen and starts its steps.
    pub(super) fn start_launch(
        &mut self,
        screen: Entity<LaunchScreen>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let events = cx.subscribe_in(
            &screen,
            window,
            |app, _, event: &LaunchEvent, window, cx| match event {
                LaunchEvent::Retry => app.launch_retry(cx),
                // The step being waited on is left behind ("skipped" in the log).
                LaunchEvent::WorkOffline => app.launch_ready(window, cx),
            },
        );
        window.focus(&screen.focus_handle(cx), cx);
        let signed_in = {
            let s = self.session.read(cx);
            !s.is_live() || s.account().is_some()
        };
        self.launch = Some(Launching {
            screen: screen.clone(),
            signed_in,
            waiting: None,
            _events: events,
        });
        screen.update(cx, |s, cx| {
            s.begin(Step::Session, cx);
            s.finish(Step::Session, cx);
        });
        let from_cache = signed_in && self.session.read(cx).opened_from_cache();
        if signed_in && !from_cache {
            self.launch_connect(window, cx);
        } else {
            self.launch_ready(window, cx);
        }
    }

    /// Waits for the connection.
    fn launch_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch.waiting = Some(Step::Connect);
        launch.screen.update(cx, |s, cx| s.begin(Step::Connect, cx));
        if settled(self.session.read(cx).status()) {
            self.launch_connected(window, cx);
        }
    }

    /// A session event, while the launch may be waiting for it.
    pub(super) fn launch_heard(
        &mut self,
        event: &SessionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(waiting) = self.launch.as_ref().and_then(|l| l.waiting) else {
            return;
        };
        match (waiting, event) {
            (Step::Connect, SessionEvent::Status(_)) if settled(self.session.read(cx).status()) => {
                self.launch_connected(window, cx);
            }
            // Asking for them changes the topic too: only their answer (or its failure) ends
            // the wait.
            (Step::Workspaces, SessionEvent::Workspaces)
                if !self.session.read(cx).workspaces().fetching() =>
            {
                self.launch_workspaces_done(window, cx);
            }
            _ => {}
        }
    }

    fn launch_connected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(launch) = &mut self.launch {
            launch.waiting = None;
            launch
                .screen
                .update(cx, |s, cx| s.finish(Step::Connect, cx));
        }
        self.launch_workspaces(window, cx);
    }

    /// The person's workspaces (live and signed in), waited for while on their way.
    fn launch_workspaces(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_their_way = {
            let s = self.session.read(cx);
            let w = s.workspaces();
            s.is_live() && s.account().is_some() && w.fetching() && !w.loaded()
        };
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch
            .screen
            .update(cx, |s, cx| s.begin(Step::Workspaces, cx));
        if on_their_way {
            launch.waiting = Some(Step::Workspaces);
        } else {
            self.launch_workspaces_done(window, cx);
        }
    }

    fn launch_workspaces_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(launch) = &self.launch {
            launch
                .screen
                .update(cx, |s, cx| s.finish(Step::Workspaces, cx));
        }
        self.launch_ready(window, cx);
    }

    /// The app is ready: the first screen.
    fn launch_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(launch) = self.launch.take() else {
            return;
        };
        launch.screen.update(cx, |s, _| s.leave());
        if launch.signed_in {
            self.open_signed_in(window, cx);
        } else {
            self.show_onboarding(OnboardingStep::Servers, None, window, cx);
        }
    }

    /// Try again: the connection tries now (and the workspaces are asked for again), and
    /// "Taking longer than usual" waits again.
    fn launch_retry(&mut self, cx: &mut Context<Self>) {
        let Some(launch) = &self.launch else {
            return;
        };
        let screen = launch.screen.clone();
        self.session.update(cx, |s, cx| s.retry_now(cx));
        screen.update(cx, |s, cx| s.retry(cx));
        if screen.read(cx).launch().current() == Some(Step::Workspaces) {
            self.session.update(cx, |s, cx| s.refresh_workspaces(cx));
        }
    }
}

/// Live and signed in, the person's workspaces not in yet.
pub(super) fn workspaces_unknown(session: &Entity<Session>, cx: &App) -> bool {
    let s = session.read(cx);
    s.is_live() && s.account().is_some() && Need::of(s.workspaces()) == Need::Unknown
}

impl AppView {
    /// Someone signed in (or the sample) at launch: the username step if they never chose
    /// it, the first run if they have no workspace, else the main view.
    fn open_signed_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let step = {
            let s = self.session.read(cx);
            let unconfirmed = s.account().is_some_and(|a| !a.principal.username_confirmed);
            if !s.is_live() || s.account().is_none() {
                None
            } else if unconfirmed {
                Some(OnboardingStep::Username)
            } else if Need::of(s.workspaces()) == Need::FirstRun {
                Some(OnboardingStep::FirstRun)
            } else {
                None
            }
        };
        match step {
            Some(step) => self.show_onboarding(step, None, window, cx),
            None => self.show_main(None, window, cx),
        }
    }

    /// The main view opened before the workspaces were in: once they are, it stays (none
    /// means its Get started page, shown in the main pane, G80: what the person was typing
    /// stays where it was).
    pub(super) fn arrival_heard(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        if !self.arriving || !matches!(event, SessionEvent::Workspaces) {
            return;
        }
        if Need::of(self.session.read(cx).workspaces()) != Need::Unknown {
            self.arriving = false;
        }
    }
}
