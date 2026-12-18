//! The main pane's places whose pages open a workspace: "Create a workspace" (S12: what it
//! makes or joins) and Discover (S18: a community joined, or already joined). Each page is
//! mounted while its place is open and dropped as it closes.

use gpui::{AppContext as _, Context};
use kizuna_feature_admin::{DiscoverEvent, DiscoverScreen};
use kizuna_feature_workspaces::{NewWorkspaceEvent, NewWorkspaceScreen};

use super::main_pane::MainPane;
use super::nav::Place;

impl MainPane {
    /// "Create a workspace" shows its page while it is the place; what it makes or joins opens.
    pub(super) fn mount_new_workspace(&mut self, cx: &mut Context<Self>) {
        if self.place != Some(Place::NewWorkspace) {
            self.new_workspace = None;
            return;
        }
        if self.new_workspace.is_some() {
            return;
        }
        let session = self.session.clone();
        let screen = cx.new(|cx| NewWorkspaceScreen::new(session, cx));
        let opened = cx.subscribe(&screen, |pane, _, event: &NewWorkspaceEvent, cx| {
            let NewWorkspaceEvent::Opened(workspace) = *event;
            pane.nav
                .update(cx, |nav, cx| nav.open_workspace(workspace, cx));
        });
        self.new_workspace = Some((screen, opened));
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
