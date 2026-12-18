//! A workspace's settings (S18, `kizuna_feature_admin`): the workspace menu's "Workspace
//! settings" opens them for the open workspace, in place of the sidebar and the main pane
//! (the rail stays). Their navigation tracks the sidebar's region and their page the main
//! pane's, so F6 moves between them. Back, Esc, or going elsewhere (the rail, a notification)
//! closes them, and focus goes back where it was as they opened. Settings (S17) open over
//! them, and give them back as they close.

use gpui::{AppContext as _, Context, Entity, Subscription, WeakFocusHandle, Window};
use kizuna_feature_admin::{AdminEvent, AdminScreen, Page, Regions};
use kizuna_feature_workspaces::OpenWorkspaceSettings;

use super::names::{MAIN, SIDEBAR};
use super::{Place, Shell};

/// The settings open, where the window was as they opened, and where focus was.
pub(super) struct Open {
    screen: Entity<AdminScreen>,
    place: Option<Place>,
    before: Option<WeakFocusHandle>,
    _closed: Subscription,
    _changed: Subscription,
}

impl Shell {
    /// The settings open now, if any (the render, and tests).
    #[must_use]
    pub fn admin_screen(&self) -> Option<Entity<AdminScreen>> {
        self.admin.as_ref().map(|open| open.screen.clone())
    }

    /// "Workspace settings": the open workspace's, at Overview, once the menu that asked has
    /// closed and given focus back (so Esc returns it there).
    pub(super) fn open_admin(
        &mut self,
        _: &OpenWorkspaceSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.defer_in(window, |shell, window, cx| shell.open_admin_now(window, cx));
    }

    fn open_admin_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (workspace, place) = {
            let nav = self.nav.read(cx);
            (nav.workspace(), nav.place())
        };
        let Some(workspace) = workspace else {
            return;
        };
        if self
            .admin
            .as_ref()
            .is_some_and(|open| open.screen.read(cx).workspace() == workspace)
        {
            return;
        }
        let before = self.admin.take().map_or_else(
            || window.focused(cx).map(|h| h.downgrade()),
            |open| open.before,
        );
        let regions = Regions {
            nav: self.regions.container(SIDEBAR).clone(),
            page: self.regions.container(MAIN).clone(),
        };
        let session = self.session.clone();
        let screen =
            cx.new(|cx| AdminScreen::new(session, workspace, regions, Page::Overview, window, cx));
        let closed = cx.subscribe_in(&screen, window, |shell, _, event, window, cx| {
            let AdminEvent::Close = *event;
            shell.close_admin(window, cx);
        });
        // Another page: the row draws it.
        let changed = cx.observe(&screen, |_, _, cx| cx.notify());
        self.admin = Some(Open {
            screen: screen.clone(),
            place,
            before,
            _closed: closed,
            _changed: changed,
        });
        screen.update(cx, |screen, cx| screen.focus(window, cx));
        cx.notify();
    }

    /// The settings close: focus goes back where it was (or to the main pane).
    pub(super) fn close_admin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.admin.take() else {
            return;
        };
        cx.notify();
        // Back to where it was (the panes come back with this frame); else the main pane,
        // once it is drawn again.
        match open.before.and_then(|h| h.upgrade()) {
            Some(handle) => window.focus(&handle, cx),
            None => {
                let main = self.regions.container(MAIN).clone();
                window.focus(&main, cx);
            }
        }
    }

    /// The window went elsewhere (the rail, a notification, a link): the settings close.
    pub(super) fn follow_admin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let moved = self
            .admin
            .as_ref()
            .is_some_and(|open| open.place != self.nav.read(cx).place());
        if moved {
            self.close_admin(window, cx);
        }
    }
}
