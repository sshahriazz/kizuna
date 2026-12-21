//! The main pane's places whose pages open a workspace: "Create a workspace" (S12: what it
//! makes, and S19's join screen with its preview for joining, G79), Get started (S19's first
//! run, shown in the pane while the person has no workspace, G80) and Discover (S18: a
//! community joined, or already joined). Each page is mounted while its place is open and
//! dropped as it closes.
//!
//! An invite link opened from outside the app (G78, [`MainPane::open_link`]) goes to the join
//! screen of the page open (Get started's, else Create a workspace's), its code looked up.

use gpui::{AnyView, AppContext as _, Context, Entity, Subscription};
use kizuna_client_view::onboarding::LinkOpened;
use kizuna_feature_admin::{DiscoverEvent, DiscoverScreen};
use kizuna_feature_onboarding::{FirstRunEvent, FirstRunScreen, JoinEvent, JoinScreen};
use kizuna_feature_workspaces::{NewWorkspaceEvent, NewWorkspaceScreen};

use super::main_pane::MainPane;
use super::nav::Place;

/// A page that opens a workspace, mounted for its place.
pub(super) struct Mounted {
    pub place: Place,
    pub view: AnyView,
    /// Its join screen (an invite link opened from outside goes there).
    join: Entity<JoinScreen>,
    first_run: Option<Entity<FirstRunScreen>>,
    _events: Vec<Subscription>,
}

impl MainPane {
    /// "Create a workspace" or Get started shows its page while it is the place; what it
    /// makes or joins opens. An invite link waiting for it goes to its join screen.
    pub(super) fn mount_new_workspace(&mut self, cx: &mut Context<Self>) {
        let place = match self.place {
            Some(place @ (Place::NewWorkspace | Place::GetStarted)) => place,
            _ => {
                self.new_workspace = None;
                return;
            }
        };
        if self.new_workspace.as_ref().is_none_or(|m| m.place != place) {
            self.new_workspace = Some(self.mount_page(place, cx));
        }
        if let Some(link) = self.link.take() {
            self.give_link(link, cx);
        }
    }

    fn mount_page(&self, place: Place, cx: &mut Context<Self>) -> Mounted {
        let session = self.session.clone();
        let join = {
            let session = session.clone();
            cx.new(|cx| JoinScreen::new(session, true, cx))
        };
        let joined = cx.subscribe(&join, |pane, _, event: &JoinEvent, cx| {
            if let JoinEvent::Opened(workspace) = event {
                pane.arrive(*workspace, cx);
            }
        });
        let made = |pane: &mut Self, _, event: &NewWorkspaceEvent, cx: &mut Context<Self>| {
            let NewWorkspaceEvent::Opened(workspace) = *event;
            pane.arrive(workspace, cx);
        };
        if place == Place::NewWorkspace {
            join.update(cx, |j, _| j.set_under_section());
            let page = {
                let join: AnyView = join.clone().into();
                cx.new(|cx| NewWorkspaceScreen::with_join(session, join, cx))
            };
            let opened = cx.subscribe(&page, made);
            return Mounted {
                place,
                view: page.into(),
                join,
                first_run: None,
                _events: vec![joined, opened],
            };
        }
        // Get started: S19's first run, its create form S12's (features don't depend on each
        // other: the app puts them together).
        let create = {
            let session = session.clone();
            cx.new(|cx| NewWorkspaceScreen::create_only(session, cx))
        };
        let created = cx.subscribe(&create, made);
        let first_run = cx.new(|cx| FirstRunScreen::new(session, create.into(), false, cx));
        let join = first_run.read(cx).join().clone();
        let asked = cx.subscribe(
            &first_run,
            |pane, _, event: &FirstRunEvent, cx| match *event {
                FirstRunEvent::Opened(workspace) => pane.arrive(workspace, cx),
                FirstRunEvent::Discover => {
                    pane.nav.update(cx, |nav, cx| nav.open(Place::Discover, cx));
                }
                FirstRunEvent::NotNow => {}
            },
        );
        Mounted {
            place,
            view: first_run.clone().into(),
            join,
            first_run: Some(first_run),
            _events: vec![created, asked],
        }
    }

    /// An invite link opened from outside (G78): to the join screen of the page open, or Create
    /// a workspace's once it has mounted.
    pub fn open_link(&mut self, link: LinkOpened, cx: &mut Context<Self>) {
        let mounted = self
            .new_workspace
            .as_ref()
            .is_some_and(|m| Some(m.place) == self.place);
        if mounted {
            self.give_link(link, cx);
            return;
        }
        self.link = Some(link);
        let target = if self.place == Some(Place::GetStarted) {
            Place::GetStarted
        } else {
            Place::NewWorkspace
        };
        self.nav.update(cx, |nav, cx| nav.open(target, cx));
    }

    /// A workspace made or joined on the page opens, focus on the sidebar's head (G134).
    fn arrive(&mut self, workspace: kizuna_session::WorkspaceId, cx: &mut Context<Self>) {
        self.nav
            .update(cx, |nav, cx| nav.open_workspace(workspace, cx));
        cx.emit(super::main_pane::PaneEvent::Arrived);
    }

    /// Where keys go in the mounted page's join screen, if a page is mounted.
    pub(super) fn join_focus(&self, cx: &gpui::App) -> Option<gpui::FocusHandle> {
        let mounted = self.new_workspace.as_ref()?;
        Some(mounted.join.read(cx).first_focus(cx))
    }

    fn give_link(&mut self, link: LinkOpened, cx: &mut Context<Self>) {
        let Some(mounted) = &self.new_workspace else {
            return;
        };
        if let Some(first_run) = &mounted.first_run {
            first_run.update(cx, |f, cx| {
                f.choose_join(cx);
            });
        }
        mounted.join.update(cx, |join, cx| join.open_link(link, cx));
        cx.notify();
    }

    /// Discover shows its page while it is the place; a community
    /// joined, or already joined, opens.
    pub(super) fn mount_discover(&mut self, cx: &mut Context<Self>) {
        if self.place != Some(Place::Discover) {
            self.discover = None;
            return;
        }
        if self.discover.is_some() {
            return;
        }
        let session = self.session.clone();
        let screen = cx.new(|cx| DiscoverScreen::new(session, cx));
        let opened = cx.subscribe(&screen, |pane, _, event: &DiscoverEvent, cx| {
            let DiscoverEvent::Open(workspace) = *event;
            pane.nav
                .update(cx, |nav, cx| nav.open_workspace(workspace, cx));
        });
        self.discover = Some((screen, opened));
    }
}
