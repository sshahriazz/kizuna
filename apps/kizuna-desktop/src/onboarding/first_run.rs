//! The first run (S19: create or join a workspace, Browse communities, Not now), and the choice
//! between it and the main window once someone is signed in with nothing left to join.
//!
//! The person's workspaces decide: none, the first run, a full page as in v1; some, the main
//! window. A new account usually chooses its username before the list is in, so onboarding
//! waits for it ([`crate::timing::WORKSPACES_WAIT`], the username screen still showing), then
//! chooses. If it takes longer still, the main window opens; should the list then come back
//! empty, its main pane shows Get started in place of a channel (G80), so nothing typed there
//! is lost.

use gpui::{AppContext as _, Context, Entity, Subscription, Task, Window};
use kizuna_client_view::onboarding::Need;
use kizuna_feature_onboarding::{FirstRunEvent, FirstRunScreen};
use kizuna_feature_workspaces::{NewWorkspaceEvent, NewWorkspaceScreen};
use kizuna_session::{Session, SessionEvent};

use super::{Built, Onboarding, OnboardingEvent, Shown};
use crate::timing::WORKSPACES_WAIT;

/// Waiting for the person's workspaces: the list heard, or the wait over.
pub(super) struct Wait {
    _heard: Subscription,
    _over: Task<()>,
}

impl Onboarding {
    /// Signed in, nothing left to join: the first run when the person's workspaces are none,
    /// the main window when they are some, and a short wait for them while they aren't in.
    pub(super) fn first_run_or_finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return cx.emit(OnboardingEvent::Finished(None));
        };
        match Need::of(session.read(cx).workspaces()) {
            Need::FirstRun => {
                let built = Self::build_first_run(&session, cx);
                self.show(built, window, cx);
            }
            Need::Workspaces => cx.emit(OnboardingEvent::Finished(None)),
            Need::Unknown => self.wait_for_workspaces(&session, window, cx),
        }
    }

    /// The list isn't in yet: chosen once it is, or the main window after
    /// [`WORKSPACES_WAIT`].
    fn wait_for_workspaces(
        &mut self,
        session: &Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let heard = cx.subscribe_in(session, window, |this, session, event, window, cx| {
            let known = Need::of(session.read(cx).workspaces()) != Need::Unknown;
            if matches!(event, SessionEvent::Workspaces) && known && this.wait.take().is_some() {
                this.first_run_or_finish(window, cx);
            }
        });
        let over = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(WORKSPACES_WAIT).await;
            let _ = this.update(cx, |this, cx| {
                if this.wait.take().is_some() {
                    cx.emit(OnboardingEvent::Finished(None));
                }
            });
        });
        self.wait = Some(Wait {
            _heard: heard,
            _over: over,
        });
    }

    /// Whether onboarding waits for the person's workspaces now (tests).
    #[must_use]
    pub fn waiting_for_workspaces(&self) -> bool {
        self.wait.is_some()
    }

    pub(super) fn build_first_run(session: &Entity<Session>, cx: &mut Context<Self>) -> Built {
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
}
