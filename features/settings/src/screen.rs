//! Settings in place of the sidebar and the main pane (docs/04 §9.4 *Side navigation
//! (settings)*): the navigation in the sidebar's region, the open page in the main pane's, so
//! F6 moves between them as it does in the shell. Esc (anywhere in Settings, nothing over it)
//! or Back closes Settings; the host puts focus back where it was.
//!
//! Each page is its own view, made as it opens: what it reads (its topics) redraws it alone,
//! never the navigation; leaving it drops it (its fetches are asked for again next time).

use std::rc::Rc;

use gpui::{
    AnyView, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Render, Subscription,
    Window,
};
use kizuna_session::{Session, rendered};
use kizuna_ui_kit::Dismiss;
use kizuna_ui_kit::media::MediaSource;
use kizuna_ui_kit::prelude::*;

use crate::Page;
use crate::appearance::AppearancePage;
use crate::names::SCREEN_VIEW;
use crate::nav::{NavEvent, SettingsNav};
use crate::pages::{
    AccessibilityPage, KeybindingsPage, PlainPage, PrivacyPage, ProfilePage, SecurityPage,
    SessionsPage, Zones,
};
use kizuna_client_view::settings::words;

/// What Settings asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsEvent {
    /// Back, or Esc: Settings closes.
    Close,
    /// About's "Show licences": the licences window.
    Licences,
}

/// Makes the notifications page's body (S10's settings; features don't depend on each other,
/// so the host hands it in).
pub type NotificationsPage = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// What the host gives Settings: the regions it draws in, the notifications' body, and what
/// it knows of time zones (Profile's menu).
pub struct Hosts {
    /// The sidebar's region: the navigation tracks it.
    pub nav: FocusHandle,
    /// The main pane's region: the page tracks it.
    pub page: FocusHandle,
    pub notifications: NotificationsPage,
    pub zones: Zones,
}

/// Settings. Make it with `cx.new` and [`SettingsScreen::new`] as it opens.
pub struct SettingsScreen {
    session: Entity<Session>,
    nav: Entity<SettingsNav>,
    page: Page,
    view: AnyView,
    hosts: Hosts,
    _nav: Subscription,
}

impl EventEmitter<SettingsEvent> for SettingsScreen {}

impl SettingsScreen {
    /// Settings open at `page`.
    pub fn new(
        session: Entity<Session>,
        hosts: Hosts,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nav = {
            let container = hosts.nav.clone();
            cx.new(|cx| SettingsNav::new(container, page, cx))
        };
        let asked =
            cx.subscribe_in(
                &nav,
                window,
                |screen, _, event: &NavEvent, window, cx| match *event {
                    NavEvent::Back => cx.emit(SettingsEvent::Close),
                    NavEvent::Show(page) => screen.show(page, window, cx),
                },
            );
        let view = make(page, &session, &hosts, cx.weak_entity(), window, cx);
        Self {
            session,
            nav,
            page,
            view,
            hosts,
            _nav: asked,
        }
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

    /// The picture Profile's avatar draws, if Profile is open and draws one (tests: the server's
    /// copy is filed as `avatar:<file>`).
    #[must_use]
    pub fn profile_picture(&self, cx: &App) -> Option<MediaSource> {
        let page = self.view.clone().downcast::<ProfilePage>().ok()?;
        page.read(cx).picture_now(cx)
    }

    /// Opens `page` (the navigation follows).
    pub fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.page = page;
        self.nav.update(cx, |nav, cx| nav.set_page(page, cx));
        let me = cx.weak_entity();
        self.view = make(page, &self.session, &self.hosts, me, window, cx);
        cx.notify();
    }

    /// Focus goes into the navigation, on the open page's row (as Settings opens).
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.nav.update(cx, |nav, cx| nav.focus(window, cx));
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(SettingsEvent::Close);
    }
}

/// `page`'s view.
fn make(
    page: Page,
    session: &Entity<Session>,
    hosts: &Hosts,
    screen: gpui::WeakEntity<SettingsScreen>,
    window: &mut Window,
    cx: &mut Context<SettingsScreen>,
) -> AnyView {
    let session = session.clone();
    match page {
        Page::Sessions => cx.new(|cx| SessionsPage::new(session, cx)).into(),
        Page::Security => cx.new(|cx| SecurityPage::new(session, cx)).into(),
        Page::Privacy => cx.new(|cx| PrivacyPage::new(session, cx)).into(),
        Page::Appearance => cx.new(|cx| AppearancePage::new(session, cx)).into(),
        Page::Accessibility => cx.new(|cx| AccessibilityPage::new(session, cx)).into(),
        Page::Keybindings => cx.new(|cx| KeybindingsPage::new(session, cx)).into(),
        Page::Notifications => {
            let body = (hosts.notifications)(window, cx);
            cx.new(|_| PlainPage::notifications(body)).into()
        }
        Page::Profile => {
            let zones = hosts.zones.clone();
            cx.new(|cx| ProfilePage::new(session, zones, window, cx))
                .into()
        }
        Page::About => {
            let licences = Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = screen.update(cx, |_, cx| cx.emit(SettingsEvent::Licences));
            });
            cx.new(|cx| PlainPage::about(licences, cx)).into()
        }
    }
}

impl Render for SettingsScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(SCREEN_VIEW, cx);
        div()
            .id("settings")
            .key_context(words::SETTINGS)
            .on_action(cx.listener(Self::dismiss))
            .size_full()
            .flex()
            .child(self.nav.clone())
            .child(
                div()
                    .id("settings-page")
                    .track_focus(&self.hosts.page)
                    .role(Role::Main)
                    .aria_label(SharedString::from(self.page.title()))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.view.clone()),
            )
    }
}
