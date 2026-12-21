//! The sidebar's menus (S14): the workspace menu's channel items, a category's header
//! folding it, and a row's menu (a channel's, a section's, a category's) on right-click
//! (where the pointer is) or Shift+F10 (under the focused row).

use std::rc::Rc;

use gpui::{Context, Pixels, Point};
use kizuna_client_view::ViewModel as _;
use kizuna_client_view::channel_list::{ChannelListRow, Group};
use kizuna_client_view::channels::words::{CHANNEL_ACTIONS, SECTION_ACTIONS};
use kizuna_client_view::inbox::levels::{self, LevelsModel};
use kizuna_feature_channels::row_menu::RowLevels;
use kizuna_feature_channels::{ShowDetails, row_menu};
use kizuna_feature_workspaces::HeadEvent;
use kizuna_session::CategoryId;
use kizuna_ui_kit::menu::{self as kit_menu, Menu};
use kizuna_ui_kit::overlay::{Kind, TriggerBounds};
use kizuna_ui_kit::prelude::*;

use super::Sidebar;
use crate::shell::nav::Place;

impl Sidebar {
    /// The workspace menu's channel items (S14).
    pub(super) fn head_asked(
        &mut self,
        event: HeadEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.nav.read(cx).workspace() else {
            return;
        };
        match event {
            HeadEvent::CreateChannel | HeadEvent::CreateCategory => {
                let category = event == HeadEvent::CreateCategory;
                self.dialogs
                    .update(cx, |d, cx| d.create(workspace, category, window, cx));
            }
            HeadEvent::BrowseChannels => self.open(Place::BrowseChannels, cx),
            HeadEvent::NotificationSettings => self.notification_settings(window, cx),
        }
    }

    /// The notification settings, in the sidebar's dialog slot (focus comes back to what
    /// opened them).
    fn notification_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        kizuna_feature_inbox::settings::open(self, |s: &mut Self| &mut s.dialog, window, cx);
    }

    /// A category's +: Create channel with that category chosen.
    pub(in crate::shell) fn create_in(
        &mut self,
        category: CategoryId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.nav.read(cx).workspace() else {
            return;
        };
        self.dialogs
            .update(cx, |d, cx| d.create_in(workspace, category, window, cx));
    }

    /// A category's header was pressed: it collapses or expands (synced).
    pub(in crate::shell) fn fold(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(feed) = &self.channels else { return };
        if let Some(ChannelListRow::Category(c)) = feed.model().rows.get(index)
            && let Group::Category(category) = c.group
        {
            let collapsed = !c.collapsed;
            self.dialogs
                .update(cx, |d, cx| d.collapse(category, collapsed, cx));
        }
    }

    /// Row `index`'s menu (a channel's, a section's, a category's), at `at` (the pointer) or
    /// where the pointer is.
    pub(super) fn open_menu(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(feed), Some(workspace)) = (&self.channels, self.nav.read(cx).workspace()) else {
            return;
        };
        let Some(row) = feed.model().rows.get(index).cloned() else {
            return;
        };
        let dialogs = &self.dialogs;
        let (name, entries) = match row {
            ChannelListRow::Channel(c) => {
                let engine = self.session.read(cx).engine();
                let Some(menu) =
                    kizuna_client_view::channels::channel_menu(engine, workspace, c.id)
                else {
                    return;
                };
                let nav = self.nav.clone();
                let details = move |window: &mut Window, cx: &mut App| {
                    nav.update(cx, |nav, cx| nav.open(Place::Channel(c.id), cx));
                    window.defer(cx, |window, cx| {
                        window.dispatch_action(Box::new(ShowDetails), cx);
                    });
                };
                let name = format!("{CHANNEL_ACTIONS}: #{}", c.label);
                let minute = kizuna_feature_messaging::Clock::current(cx).minute();
                let scope = levels::channel(c.id, Some(workspace), minute);
                let me = cx.weak_entity();
                let levels = RowLevels {
                    model: LevelsModel::build(engine, &scope),
                    settings: Rc::new(move |window, cx| {
                        let _ = me.update(cx, |s, cx| s.notification_settings(window, cx));
                    }),
                };
                (
                    name,
                    row_menu::channel_entries(&menu, dialogs, details, levels),
                )
            }
            ChannelListRow::Category(c) => {
                let name = format!("{SECTION_ACTIONS}: {}", c.label);
                match c.group {
                    Group::Category(id) => (
                        name,
                        row_menu::category_entries(
                            workspace,
                            id,
                            c.collapsed,
                            feed.model().may_create_channels,
                            dialogs,
                        ),
                    ),
                    Group::Section(id) => (name, row_menu::section_entries(id, &c.label, dialogs)),
                    Group::Starred | Group::Channels => return,
                }
            }
        };
        // The pointer's menu where it was pressed; Shift+F10's under the focused row.
        let place = match at {
            Some(at) => kit_menu::at_pointer(at),
            None => kit_menu::below(
                self.row_bounds
                    .get(index)
                    .map(TriggerBounds::get)
                    .unwrap_or_default(),
            ),
        };
        self.menu.open(
            Kind::Menu,
            |s: &mut Self| &mut s.menu,
            move |window, cx| Menu::new(name, entries, place, window, cx).context(),
            window,
            cx,
        );
    }
}
