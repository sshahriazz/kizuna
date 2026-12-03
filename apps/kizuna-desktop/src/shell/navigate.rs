//! Going to any screen of the inventory by its id (slice 1.10): the
//! Developer menu's "Go to a screen", the navigation tests and the
//! per-screen accessibility snapshots all use [`ShellView::show_screen`].
//! Each screen is reached the way a person would (open the channel, then
//! the panel…), so a screen that can't be reached fails its test.

use gpui::{Bounds, Context, Window, point, px, size};
use kizuna_feature_messaging::{Conversation, PanelKind};
use kizuna_ui_kit::overlay::Side;

use super::{COMPOSER, DETAILS, MESSAGES, Panel, Route, SIDEBAR, ShellView, WORKSPACES};

impl ShellView {
    /// Closes what is open over the shell (menus, dialogs, popovers, the
    /// right panel's extras), back to #design.
    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.me_menu.close(window, cx);
        self.header_menu.close(window, cx);
        self.new_dm.close(window, cx);
        self.new_dm_view = None;
        self.status_dialog.close(window, cx);
        self.profile_card.close(window, cx);
        self.dnd_dialog.close(window, cx);
        self.dnd_view = None;
        self.notice = None;
        self.page = None;
        self.close_overlays(window, cx);
        self.panel = Panel::Details;
        self.panel_events.clear();
        self.change(cx, |s| s.right_open = false);
        self.open(Route::Channel("design"), cx);
        cx.notify();
    }

    /// Shows screen `id` (a [`kizuna_ui_kit::screen::ScreenInfo`] id) with
    /// focus in it. False if the shell doesn't show that screen (onboarding
    /// is the app's: see `AppView::show_screen`).
    pub fn show_screen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.reset(window, cx);
        match id {
            "shell.rail" => self.enter_after_render(WORKSPACES, window, cx),
            "shell.sidebar" => {
                if self.sizes.sidebar_collapsed {
                    self.change(cx, |s| s.sidebar_collapsed = false);
                }
                self.enter_after_render(SIDEBAR, window, cx);
            }
            "shell.main" | "messaging.list" | "messaging.header" => {
                self.enter_after_render(MESSAGES, window, cx);
            }
            "shell.status-bar" => {}
            "shell.right-panel" => {
                self.change(cx, |s| s.right_open = true);
                self.enter_after_render(DETAILS, window, cx);
            }
            "messaging.typing" | "messaging.composer" => {
                self.enter_after_render(COMPOSER, window, cx);
            }
            "messaging.thread-panel" => {
                let root = self
                    .pane
                    .read(cx)
                    .log()
                    .messages
                    .iter()
                    .rev()
                    .find(|m| m.thread.is_some())
                    .map(|m| m.id);
                let Some(root) = root else { return false };
                self.pane.update(cx, |p, cx| p.open_thread(root, cx));
            }
            "messaging.threads" => self.go(Route::Threads, window, cx),
            "messaging.pins" => self.show_side(PanelKind::Pins, window, cx),
            "messaging.files" => self.show_side(PanelKind::Files, window, cx),
            "conversations.dm-list" => self.go(Route::DirectMessages, window, cx),
            "conversations.new-dm" => self.new_message(window, cx),
            "conversations.forum" => {
                self.go(
                    Route::Channel(kizuna_feature_messaging::model::FORUM),
                    window,
                    cx,
                );
            }
            "people.members" => self.show_members(window, cx),
            "people.profile-card" => {
                let at = Bounds::new(point(px(480.0), px(120.0)), size(px(120.0), px(24.0)));
                self.show_profile_card("mei", at, Side::Below, window, cx);
            }
            "people.profile" => self.show_full_profile("mei", window, cx),
            "people.status" => self.open_status_editor(window, cx),
            "people.presence" => self.open_me_menu(window, cx),
            "notifications.inbox" => self.show_inbox(window, cx),
            "notifications.os" => {
                self.go(Route::Inbox, window, cx);
                self.show_notice(kizuna_feature_notifications::sample(), window, cx);
            }
            "notifications.dnd-schedule" => self.open_dnd_schedule(window, cx),
            "overlays.quick-switcher" => self.open_switcher(window, cx),
            "overlays.search" => self.open_message_search(None, window, cx),
            "overlays.emoji" => {
                let pane = self.pane.downgrade();
                let at = Bounds::new(point(px(480.0), px(700.0)), size(px(24.0), px(24.0)));
                self.open_emoji(
                    pane,
                    kizuna_feature_messaging::EmojiFor::Composer,
                    at,
                    window,
                    cx,
                );
            }
            "overlays.invite" => self.open_invite(window, cx),
            "overlays.create-channel" => {
                self.open_create(kizuna_feature_overlays::CreateKind::Channel, window, cx);
            }
            "overlays.confirm" => {
                self.confirm(
                    kizuna_feature_overlays::Confirm::LeaveWorkspace("kizuna"),
                    window,
                    cx,
                );
            }
            id if id.starts_with("admin.") => self.open_workspace_settings(Some(id), window, cx),
            id if id.starts_with("console.") => self.open_console(Some(id), window, cx),
            id if id.starts_with("agents.") => self.open_agents(Some(id), window, cx),
            id if id.starts_with("settings.") => self.open_settings(Some(id), window, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The conversation the main pane shows.
    #[must_use]
    pub fn conversation(&self, cx: &gpui::App) -> Conversation {
        self.pane.read(cx).conversation()
    }
}
