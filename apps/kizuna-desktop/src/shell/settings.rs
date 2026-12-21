//! Settings in the shell (S17, `kizuna_feature_settings`): ⌘,, the presence picker's Settings
//! or the app menu's "Settings…" open it in place of the sidebar and the main pane (the rail
//! and the status bar stay; the right panel and the composer give way). Its navigation tracks
//! the sidebar's region and its page the main pane's, so F6 keeps working. Back or Esc closes
//! it, and focus goes back to where it was.
//!
//! Its Notifications page is S10's settings form, made here (features don't depend on each
//! other), whose "Do not disturb schedule" opens S10's dialog in the shell's slot. Its
//! Profile page's time zones come from this device's time zone database.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyView, AppContext as _, Context, Entity, Subscription, WeakFocusHandle, Window};
use kizuna_feature_settings::{
    Hosts, NotificationsPage, OpenSettings, Page, SettingsEvent, SettingsScreen, Zones,
};
use kizuna_ui_kit::prelude::*;

use super::Shell;
use super::names::{MAIN, SIDEBAR};

/// Settings while open, and where focus was before.
#[derive(Default)]
pub(super) struct Open {
    screen: Option<(Entity<SettingsScreen>, Subscription)>,
    before: Option<WeakFocusHandle>,
}

impl Open {
    /// Settings' view, while open.
    pub(super) fn view(&self) -> Option<&Entity<SettingsScreen>> {
        self.screen.as_ref().map(|(screen, _)| screen)
    }
}

impl Shell {
    /// ⌘, (or the app menu's "Settings…").
    pub(super) fn open_settings_action(
        &mut self,
        _: &OpenSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(window, cx);
    }

    /// Opens Settings, focus on the open page's row (if open already, focus goes there).
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = self.settings.view().cloned() {
            screen.update(cx, |s, cx| s.focus(window, cx));
            return;
        }
        self.settings.before = window.focused(cx).map(|h| h.downgrade());
        let session = self.session.clone();
        let schedule_from = cx.weak_entity();
        let notifications: NotificationsPage = {
            let session = session.clone();
            Rc::new(move |_: &mut Window, cx: &mut App| -> AnyView {
                let shell = schedule_from.clone();
                let open_schedule = Rc::new(move |window: &mut Window, cx: &mut App| {
                    let _ = shell.update(cx, |shell, cx| {
                        kizuna_feature_inbox::schedule::open(
                            shell,
                            |s: &mut Self| &mut s.schedule,
                            window,
                            cx,
                        );
                    });
                });
                kizuna_feature_inbox::settings::form(session.clone(), open_schedule, cx).into()
            })
        };
        let hosts = Hosts {
            nav: self.regions.container(SIDEBAR).clone(),
            page: self.regions.container(MAIN).clone(),
            notifications,
            zones: Zones {
                device: crate::calendar::device_zone_name(),
                offset_in: Arc::new(crate::calendar::offset_in),
            },
        };
        let screen = cx.new(|cx| SettingsScreen::new(session, hosts, Page::Profile, window, cx));
        let asked = cx.subscribe_in(
            &screen,
            window,
            |shell, _, event: &SettingsEvent, window, cx| match event {
                SettingsEvent::Close => shell.close_settings(window, cx),
                SettingsEvent::Licences => crate::licences::open(cx),
            },
        );
        screen.update(cx, |s, cx| s.focus(window, cx));
        self.set_peek(false, cx);
        self.settings.screen = Some((screen, asked));
        cx.notify();
    }

    /// Closes Settings; focus goes back to where it was (or to the main pane).
    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.screen.take().is_none() {
            return;
        }
        match self.settings.before.take().and_then(|h| h.upgrade()) {
            Some(handle) => window.focus(&handle, cx),
            None => {
                self.regions.focus(MAIN, window, cx);
            }
        }
        cx.notify();
    }

    /// Settings, while open (tests).
    #[must_use]
    pub fn settings_screen(&self) -> Option<&Entity<SettingsScreen>> {
        self.settings.view()
    }
}
