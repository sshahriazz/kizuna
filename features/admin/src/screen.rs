//! A workspace's settings in place of the sidebar and the main pane (docs/04 §9.4 *Side
//! navigation (settings)*): the navigation in the sidebar's region, the open page in the main
//! pane's, so F6 moves between them as it does in the shell. Esc (anywhere in them, nothing
//! over it) or Back closes them; the host puts focus back where it was. Leaving the workspace
//! (or it going away) closes them too.
//!
//! The navigation and each page are views of their own, side by side in the host's row
//! ([`AdminScreen::element`]); each page is made as it opens: what it reads (its topics) redraws it alone,
//! never the navigation; leaving it drops it (its fetches are asked for again next time).

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, StyleRefinement,
    Subscription, Window,
};
use kizuna_session::{Observed, Session, Topic, WorkspaceId, observe_topic};
use kizuna_ui_kit::layout::side_nav;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::{Dismiss, a11y};

use crate::Page;
use crate::nav::{AdminNav, NavEvent};
use crate::pages;

/// What the settings ask of their host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminEvent {
    /// Back, or Esc, or the workspace went away: the settings close.
    Close,
}

/// The host's regions the settings draw in.
pub struct Regions {
    /// The sidebar's region: the navigation tracks it.
    pub nav: FocusHandle,
    /// The main pane's region: the page tracks it.
    pub page: FocusHandle,
}

/// A workspace's settings. Make it with `cx.new` and [`AdminScreen::new`] as they open.
pub struct AdminScreen {
    session: Entity<Session>,
    workspace: WorkspaceId,
    nav: Entity<AdminNav>,
    page: Page,
    view: AnyView,
    regions: Regions,
    _nav: Subscription,
    _workspaces: Observed,
}

impl EventEmitter<AdminEvent> for AdminScreen {}

/// `workspace`'s name, if the person is in it.
fn name(session: &Entity<Session>, workspace: WorkspaceId, cx: &App) -> Option<String> {
    session
        .read(cx)
        .engine()
        .workspaces()
        .get(workspace)
        .map(|w| w.name.clone())
}

impl AdminScreen {
    /// `workspace`'s settings open at `page`.
    pub fn new(
        session: Entity<Session>,
        workspace: WorkspaceId,
        regions: Regions,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = name(&session, workspace, cx).unwrap_or_default();
        let nav = {
            let container = regions.nav.clone();
            cx.new(|cx| AdminNav::new(container, page, title, cx))
        };
        let asked =
            cx.subscribe_in(
                &nav,
                window,
                |screen, _, event: &NavEvent, window, cx| match *event {
                    NavEvent::Back => cx.emit(AdminEvent::Close),
                    NavEvent::Show(page) => screen.show(page, window, cx),
                },
            );
        let workspaces = observe_topic(
            &session,
            Topic::Workspaces,
            cx,
            |screen: &mut Self, _, cx| match name(&screen.session, screen.workspace, cx) {
                Some(title) => screen.nav.update(cx, |nav, cx| nav.set_title(title, cx)),
                None => cx.emit(AdminEvent::Close),
            },
        );
        let view = pages::make(page, &session, workspace, window, cx);
        Self {
            session,
            workspace,
            nav,
            page,
            view,
            regions,
            _nav: asked,
            _workspaces: workspaces,
        }
    }

    /// The workspace whose settings these are.
    #[must_use]
    pub const fn workspace(&self) -> WorkspaceId {
        self.workspace
    }

    /// The page open now.
    #[must_use]
    pub const fn page(&self) -> Page {
        self.page
    }

    /// The open page's view (tests).
    #[must_use]
    pub const fn page_view(&self) -> &AnyView {
        &self.view
    }

    /// On Overview: the square picture at `path` (`size_bytes`) taken as the file picker's
    /// choice, as Change picture takes it (tests: no picker opens). False on another page.
    pub fn use_picture_file(
        &self,
        path: std::path::PathBuf,
        size_bytes: u64,
        cx: &mut App,
    ) -> bool {
        let Ok(page) = self
            .view
            .clone()
            .downcast::<pages::overview::OverviewPage>()
        else {
            return false;
        };
        let square = kizuna_ui_kit::media::Square {
            path,
            size_bytes,
            side: 0,
        };
        page.update(cx, |page, cx| page.use_picture(Ok(square), cx));
        true
    }

    /// Opens `page` (the navigation follows).
    pub fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.page = page;
        self.nav.update(cx, |nav, cx| nav.set_page(page, cx));
        self.view = pages::make(page, &self.session, self.workspace, window, cx);
        cx.notify();
    }

    /// Focus goes into the navigation, on the open page's row (as the settings open).
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.nav.update(cx, |nav, cx| nav.focus(window, cx));
    }
}

impl AdminScreen {
    /// The settings in the host's row: the navigation and the page, each a cached region of
    /// its own, side by side (not inside a view of their own, so a page's change redraws the
    /// page alone, never the navigation). The host draws it each time it renders, and redraws
    /// when the screen changes (another page).
    pub fn element(this: &Entity<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let screen = this.read(cx);
        // The navigation narrows with the window (the kit's side navigation width).
        let width = side_nav(window, cx).width;
        let nav = a11y::cached(
            screen.nav.clone(),
            StyleRefinement::default().flex_none().h_full().w(width),
            window,
        );
        let page = a11y::cached(
            screen.view.clone(),
            StyleRefinement::default().size_full(),
            window,
        );
        let weak = this.downgrade();
        div()
            .id("admin")
            .key_context("WorkspaceSettings")
            .on_action(move |_: &Dismiss, _, cx| {
                let _ = weak.update(cx, |_, cx| cx.emit(AdminEvent::Close));
            })
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(nav)
            .child(
                div()
                    .id("admin-page")
                    .track_focus(&screen.regions.page)
                    .role(Role::Main)
                    .aria_label(SharedString::from(screen.page.title()))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(page),
            )
            .into_any_element()
    }
}
