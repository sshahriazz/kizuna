//! The settings page: a heading with **Close settings**, the navigation on
//! the left (one tab stop, selection follows focus) and the chosen page.

use gpui::{
    AnyView, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{nav_item, side_nav};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, Dismiss, form, heading, layout, screen};

use crate::SCREENS;
use crate::accessibility::AccessibilitySettings;
use crate::appearance::AppearanceSettings;
use crate::keybindings::KeybindingSettings;
use crate::notifications::{NotificationEvent, NotificationSettings};
use crate::privacy::PrivacySettings;
use crate::profile::ProfileSettings;
use crate::security::SecuritySettings;
use crate::sessions::SessionSettings;

/// What the page asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsEvent {
    /// Close settings (the close button, or Esc).
    Close,
    /// Open the do-not-disturb schedule (Notifications).
    OpenDndSchedule,
    /// Show a sample OS notification (Notifications).
    PreviewNotification,
}

pub struct SettingsPage {
    nav: RovingList,
    current: usize,
    close: FocusHandle,
    content: FocusHandle,
    scroll: ScrollHandle,
    pages: Vec<AnyView>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsPage {}

impl Focusable for SettingsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.nav.handle(self.current)
    }
}

impl SettingsPage {
    /// The page, showing Profile.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let labels = SCREENS.iter().map(|s| s.name.into()).collect();
        let mut nav = RovingList::new(labels, false, cx);
        nav.select(0);
        let notifications = cx.new(|cx| NotificationSettings::new(window, cx));
        let forwarded = cx.subscribe(&notifications, |_, _, e: &NotificationEvent, cx| {
            cx.emit(match e {
                NotificationEvent::OpenDndSchedule => SettingsEvent::OpenDndSchedule,
                NotificationEvent::PreviewNotification => SettingsEvent::PreviewNotification,
            });
        });
        // In the order of `SCREENS`.
        let pages: Vec<AnyView> = vec![
            cx.new(|cx| ProfileSettings::new(window, cx)).into(),
            cx.new(SessionSettings::new).into(),
            notifications.into(),
            cx.new(AppearanceSettings::new).into(),
            cx.new(AccessibilitySettings::new).into(),
            cx.new(|cx| KeybindingSettings::new(window, cx)).into(),
            cx.new(|cx| PrivacySettings::new(window, cx)).into(),
            cx.new(SecuritySettings::new).into(),
        ];
        debug_assert_eq!(pages.len(), SCREENS.len());
        let close = cx.focus_handle().tab_stop(true);
        Self {
            nav,
            current: 0,
            close,
            content: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            pages,
            _subscriptions: vec![forwarded],
        }
    }

    /// The id of the page shown (a [`SCREENS`] id).
    #[must_use]
    pub fn current(&self) -> &'static str {
        SCREENS[self.current].id
    }

    /// Shows the page with the [`SCREENS`] id `screen_id`; `false` if there
    /// is none. Focus stays where it is, unless it was on the navigation:
    /// then it follows.
    pub fn select(&mut self, screen_id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = SCREENS.iter().position(|s| s.id == screen_id) else {
            return false;
        };
        if self.nav.focused(window).is_some() {
            self.nav.focus(ix, window, cx);
        } else {
            self.nav.select(ix);
        }
        self.show(ix, cx);
        true
    }

    /// The view of page `screen_id` (tests, and the shell to reach in).
    #[must_use]
    pub fn page(&self, screen_id: &str) -> Option<&AnyView> {
        let ix = SCREENS.iter().position(|s| s.id == screen_id)?;
        self.pages.get(ix)
    }

    /// The view of page `screen_id` as its type.
    #[must_use]
    pub fn page_as<T: 'static>(&self, screen_id: &str) -> Option<Entity<T>> {
        self.page(screen_id)?.clone().downcast::<T>().ok()
    }

    fn show(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.current != ix {
            self.current = ix;
            self.scroll.scroll_to_item(0);
        }
        cx.notify();
    }

    /// Into the page shown: its first control.
    fn enter_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.content, cx);
        window.focus_next(cx);
    }

    fn nav_item(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = SCREENS[ix].name;
        nav_item(("settings-nav", ix), name, ix == self.current)
            .focusable(&self.nav.handle(ix))
            .debug_selector(move || format!("settings-nav-{ix}"))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(SCREENS.len())
            .on_click(cx.listener(move |v, e: &ClickEvent, window, cx| {
                v.nav.focus(ix, window, cx);
                v.show(ix, cx);
                if e.is_keyboard() {
                    v.enter_page(window, cx);
                }
            }))
            .child(name)
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.nav.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let items: Vec<_> = (0..SCREENS.len()).map(|ix| self.nav_item(ix, cx)).collect();
        let nav = focus::roving(
            side_nav("settings-nav", "Settings sections", &theme).children(items),
            Axis::Vertical,
            |v: &mut Self| &mut v.nav,
            |v, ix, _, cx| v.show(ix, cx),
            cx,
        );
        let screen = SCREENS[self.current];
        let header = screen::header("settings-title", "Settings", 1, &theme).child(
            icon_button(
                "settings-close",
                Icon::X,
                "Close settings",
                &self.close,
                &theme,
            )
            .aria_keyshortcuts("Escape")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Close))),
        );
        // The panel takes focus on the way into the page; the page body
        // inside it scrolls.
        let content = div()
            .id("settings-content")
            .track_focus(&self.content)
            .role(Role::TabPanel)
            .aria_label(screen.name)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(layout::page_body(
                "settings",
                &self.scroll,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S6))
                    .child(
                        // The title, and right under it what some pages
                        // are about (as `page_title` lays out an intro).
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(heading::page_title(
                                "settings-page",
                                screen.name,
                                None,
                                &theme,
                            ))
                            .when(screen.id == "settings.security", |d| {
                                d.child(form::hint(
                                    "security-about",
                                    crate::security::ABOUT,
                                    &theme,
                                ))
                            }),
                    )
                    .child(self.pages[self.current].clone()),
            ));
        div()
            .id("settings-page")
            .debug_selector(|| "settings-page".into())
            .key_context("SettingsPage")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(SettingsEvent::Close)))
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_app)
            .text_color(c.text_primary)
            .child(header)
            .child(layout::split(nav, content).flex_1())
    }
}
