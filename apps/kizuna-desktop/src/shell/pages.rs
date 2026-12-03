//! Full pages in the shell (slice 1.10): Settings, Workspace settings, the
//! System Console and Agents. A page takes the place of the sidebar, the
//! main pane and the right panel; the rail stays. Each has its own
//! navigation (focus goes there when it opens) and closes with its × or Esc,
//! back to the conversation with focus in the messages.
//!
//! The shell keeps a page as a view and three closures (its focus, `select`
//! and `current`), so hosting one needs nothing from the page's crate but
//! its view and its Close event.

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, Window, div,
};

use super::{MESSAGES, ShellView};

/// Which page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKind {
    /// Your settings (⌘,).
    Settings,
    /// The workspace's settings (workspace menu).
    Workspace,
    /// The operators' System Console.
    Console,
    /// Agents.
    Agents,
}

type Select = Box<dyn Fn(&str, &mut Window, &mut App) -> bool>;

/// A page in the shell.
pub(super) struct HostedPage {
    kind: PageKind,
    view: AnyView,
    focus: Box<dyn Fn(&App) -> FocusHandle>,
    select: Select,
    current: Box<dyn Fn(&App) -> &'static str>,
    _events: Vec<Subscription>,
}

/// What the shell needs of a page's view.
pub(super) trait Page: Render + Focusable {
    fn select(&mut self, screen: &str, window: &mut Window, cx: &mut Context<Self>) -> bool;
    fn current(&self) -> &'static str;
}

impl ShellView {
    /// Shows `view` as the `kind` page, keeping `events` while it shows;
    /// focus goes to its navigation once it is drawn.
    pub(super) fn open_page<T: Page>(
        &mut self,
        kind: PageKind,
        view: Entity<T>,
        events: Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.me_menu.close(window, cx);
        self.header_menu.close(window, cx);
        let (focus, select, current) = (view.clone(), view.clone(), view.clone());
        self.page = Some(HostedPage {
            kind,
            view: view.into(),
            focus: Box::new(move |cx| focus.read(cx).focus_handle(cx)),
            select: Box::new(move |screen, window, cx| {
                select.update(cx, |p, cx| p.select(screen, window, cx))
            }),
            current: Box::new(move |cx| current.read(cx).current()),
            _events: events,
        });
        self.enter_after_render(MESSAGES, window, cx);
    }

    /// Closes the page; focus goes back to the messages.
    pub fn close_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.take().is_some() {
            self.enter_after_render(MESSAGES, window, cx);
        }
    }

    /// Which page shows, if one does.
    #[must_use]
    pub fn page(&self) -> Option<PageKind> {
        self.page.as_ref().map(|p| p.kind)
    }

    /// The screen id the page shows.
    #[must_use]
    pub fn page_screen(&self, cx: &App) -> Option<&'static str> {
        self.page.as_ref().map(|p| (p.current)(cx))
    }

    /// Shows screen `id` on the open page; false if it isn't one of its.
    pub(super) fn select_on_page(&mut self, id: &str, window: &mut Window, cx: &mut App) -> bool {
        let Some(page) = &self.page else {
            return false;
        };
        (page.select)(id, window, cx)
    }

    /// The page in place of the sidebar, main pane and right panel (the
    /// Messages region, so F6 still reaches it).
    pub(super) fn render_page(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let page = self.page.as_ref()?;
        let entry = (page.focus)(cx);
        self.regions.set_entry(MESSAGES, &entry);
        Some(
            div()
                .id("page")
                .track_focus(self.regions.container(MESSAGES))
                .flex_1()
                .min_w_0()
                .h_full()
                .child(page.view.clone()),
        )
    }
}

// ── the pages ───────────────────────────────────────────────────────────────

use kizuna_feature_settings::{SettingsEvent, SettingsPage};

impl Page for SettingsPage {
    fn select(&mut self, screen: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        SettingsPage::select(self, screen, window, cx)
    }
    fn current(&self) -> &'static str {
        SettingsPage::current(self)
    }
}

impl ShellView {
    /// ⌘, (or your menu → Settings): your settings, at `screen` if given.
    pub fn open_settings(
        &mut self,
        screen: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page() != Some(PageKind::Settings) {
            let view = cx.new(|cx| SettingsPage::new(window, cx));
            let events = cx.subscribe_in(
                &view,
                window,
                |shell, _, event: &SettingsEvent, window, cx| match event {
                    SettingsEvent::Close => shell.close_page(window, cx),
                    SettingsEvent::OpenDndSchedule => shell.open_dnd_schedule(window, cx),
                    SettingsEvent::PreviewNotification => {
                        shell.show_notice(kizuna_feature_notifications::sample(), window, cx);
                    }
                },
            );
            self.open_page(PageKind::Settings, view, vec![events], window, cx);
        }
        if let Some(screen) = screen {
            self.select_on_page(screen, window, cx);
        }
    }
}

use kizuna_feature_agents::{AgentsEvent, AgentsPage};
use kizuna_feature_console::{ConsoleEvent, SystemConsole};

impl Page for SystemConsole {
    fn select(&mut self, screen: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        SystemConsole::select(self, screen, window, cx)
    }
    fn current(&self) -> &'static str {
        SystemConsole::current(self)
    }
}

impl Page for AgentsPage {
    fn select(&mut self, screen: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        AgentsPage::select(self, screen, window, cx)
    }
    fn current(&self) -> &'static str {
        AgentsPage::current(self)
    }
}

impl ShellView {
    /// Your menu → System Console (operators), at `screen` if given.
    pub fn open_console(
        &mut self,
        screen: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page() != Some(PageKind::Console) {
            let view = cx.new(|cx| SystemConsole::new(window, cx));
            let events = cx.subscribe_in(
                &view,
                window,
                |shell, _, ConsoleEvent::Close, window, cx| shell.close_page(window, cx),
            );
            self.open_page(PageKind::Console, view, vec![events], window, cx);
        }
        if let Some(screen) = screen {
            self.select_on_page(screen, window, cx);
        }
    }

    /// Workspace settings → Agents, at `screen` if given.
    pub fn open_agents(
        &mut self,
        screen: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page() != Some(PageKind::Agents) {
            let view = cx.new(|cx| AgentsPage::new(window, cx));
            let events =
                cx.subscribe_in(&view, window, |shell, _, AgentsEvent::Close, window, cx| {
                    shell.close_page(window, cx)
                });
            self.open_page(PageKind::Agents, view, vec![events], window, cx);
        }
        if let Some(screen) = screen {
            self.select_on_page(screen, window, cx);
        }
    }
}

use kizuna_feature_admin::{AdminEvent, WorkspaceSettings};

impl Page for WorkspaceSettings {
    fn select(&mut self, screen: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        WorkspaceSettings::select(self, screen, window, cx)
    }
    fn current(&self) -> &'static str {
        WorkspaceSettings::current(self)
    }
}

impl ShellView {
    /// Workspace menu → Workspace settings, at `screen` if given.
    pub fn open_workspace_settings(
        &mut self,
        screen: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page() != Some(PageKind::Workspace) {
            let view = cx.new(|cx| WorkspaceSettings::new(window, cx));
            let events =
                cx.subscribe_in(&view, window, |shell, _, event: &AdminEvent, window, cx| {
                    match event {
                        AdminEvent::Close => shell.close_page(window, cx),
                        AdminEvent::OpenAgents => shell.open_agents(None, window, cx),
                        AdminEvent::ConnectAgent => {
                            shell.open_agents(Some("agents.connect"), window, cx);
                        }
                    }
                });
            self.open_page(PageKind::Workspace, view, vec![events], window, cx);
        }
        if let Some(screen) = screen {
            self.select_on_page(screen, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::super::views::tests::{focused, key, open};
    use super::*;

    /// ⌘, opens Settings beside the rail with focus in its navigation; ↓
    /// shows the next page; Esc closes it, back to the messages.
    #[gpui::test]
    fn settings_open_and_close_by_keyboard(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.simulate_keystrokes("cmd-,");
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |v, _| v.page()),
            Some(PageKind::Settings)
        );
        assert!(cx.debug_bounds("settings.profile:populated").is_some());
        assert!(
            cx.debug_bounds("shell.main:populated").is_none(),
            "in place of the main pane"
        );
        assert!(
            cx.debug_bounds("shell.rail:populated").is_some(),
            "the rail stays"
        );
        let nav = focused(&view, cx);
        key(&view, cx, "down");
        assert_ne!(focused(&view, cx), nav);
        assert_eq!(
            view.read_with(cx, |v, cx| v.page_screen(cx)),
            Some("settings.sessions")
        );
        key(&view, cx, "escape");
        assert_eq!(view.read_with(cx, |v, _| v.page()), None);
        assert_eq!(focused(&view, cx), "messages");
    }

    /// Settings → Notifications → "Do not disturb schedule…" opens the
    /// shell's dialog over the page.
    #[gpui::test]
    fn settings_open_the_dnd_schedule(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update_in(cx, |v, window, cx| {
            v.open_settings(Some("settings.notifications"), window, cx);
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("settings.notifications:populated")
                .is_some()
        );
        let page = view
            .read_with(cx, |v, _| v.page.as_ref().map(|p| p.view.clone()))
            .unwrap();
        let page = page.downcast::<SettingsPage>().unwrap();
        page.update(cx, |_, cx| cx.emit(SettingsEvent::OpenDndSchedule));
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.dnd_schedule().is_some()));
    }

    /// Your menu → System Console; Esc closes it.
    #[gpui::test]
    fn the_console_from_your_menu(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update_in(cx, |v, window, cx| v.me_menu_pick("console", window, cx));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.page()), Some(PageKind::Console));
        assert!(cx.debug_bounds("console.supervision:populated").is_some());
        key(&view, cx, "escape");
        assert_eq!(view.read_with(cx, |v, _| v.page()), None);
    }

    /// Workspace menu → Workspace settings; its Agents link opens Agents.
    #[gpui::test]
    fn workspace_settings_lead_to_agents(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"workspace-settings".into(), window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |v, _| v.page()),
            Some(PageKind::Workspace)
        );
        assert!(cx.debug_bounds("admin.overview:populated").is_some());
        assert_eq!(focused(&view, cx), "list:Workspace settings");
        let page = view
            .read_with(cx, |v, _| v.page.as_ref().map(|p| p.view.clone()))
            .unwrap();
        let page = page.downcast::<WorkspaceSettings>().unwrap();
        page.update(cx, |_, cx| cx.emit(AdminEvent::ConnectAgent));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.page()), Some(PageKind::Agents));
        assert_eq!(
            view.read_with(cx, |v, cx| v.page_screen(cx)),
            Some("agents.connect")
        );
    }
}
