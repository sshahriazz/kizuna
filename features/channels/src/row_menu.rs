//! The sidebar's menus (slice 5.5; right-click a row, or Shift+F10 on it): a channel's (Star,
//! Move to section with your sections, New section…, No section; Leave or Hide; Channel details;
//! Notifications: the channel's level as the header's bell offers it, then Notification
//! settings…), a section's (Rename section…, Remove section) and a
//! category's (Collapse or Expand). The host opens them with the kit's `Menu`; what they do is
//! [`ChannelDialogs`]'.

use std::rc::Rc;

use gpui::{App, Entity, Window};
use kizuna_client_core::backend::SectionId;
use kizuna_client_view::channels::ChannelMenu;
use kizuna_client_view::channels::words::{
    COLLAPSE, DETAILS_ITEM, EXPAND, HIDE_CHANNEL, LEAVE_CHANNEL, MOVE_TO, NEW_SECTION, NO_SECTION,
    NOTIFICATIONS, REMOVE_SECTION, RENAME_SECTION, SHOW_CHANNEL, STAR, UNSTAR,
};
use kizuna_client_view::inbox::levels::LevelsModel;
use kizuna_client_view::inbox::words::NOTIFICATION_SETTINGS;
use kizuna_client_view::workspaces::menu::CREATE_CHANNEL;
use kizuna_session::{CategoryId, WorkspaceId};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{MenuEntry, item, separator};
use kizuna_ui_kit::traits::Disableable as _;

use crate::ChannelDialogs;

/// What a menu item does with the dialogs, once the menu has closed (focus back on the row).
fn later(
    dialogs: &Entity<ChannelDialogs>,
    act: impl Fn(&mut ChannelDialogs, &mut Window, &mut gpui::Context<ChannelDialogs>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let dialogs = dialogs.clone();
    let act = Rc::new(act);
    move |window, cx| {
        let (dialogs, act) = (dialogs.clone(), Rc::clone(&act));
        window.defer(cx, move |window, cx| {
            dialogs.update(cx, |d, cx| act(d, window, cx));
        });
    }
}

/// Opens the notification settings where the host keeps them.
pub type OpenSettings = Rc<dyn Fn(&mut Window, &mut App)>;

/// A channel's notification level, for its menu's Notifications.
pub struct RowLevels {
    /// The channel's level ([`kizuna_client_view::inbox::levels::channel`]).
    pub model: LevelsModel,
    /// Opens the notification settings where the host keeps them.
    pub settings: OpenSettings,
}

/// Notifications' submenu: the levels (the chosen one marked), then Notification settings….
fn level_entries(levels: RowLevels, dialogs: &Entity<ChannelDialogs>) -> Vec<MenuEntry> {
    let scope = levels.model.scope;
    let mut entries: Vec<MenuEntry> = levels
        .model
        .options
        .iter()
        .enumerate()
        .map(|(i, option)| {
            let level = option.level;
            let row = item(format!("channel-menu-level-{i}"), option.label)
                .chosen(option.chosen)
                .on_choose(later(dialogs, move |d, _, cx| {
                    d.set_level(scope, level, cx)
                }));
            match option.detail {
                Some(detail) => row.detail(detail).entry(),
                None => row.entry(),
            }
        })
        .collect();
    let settings = levels.settings;
    entries.push(separator());
    entries.push(
        item("channel-menu-notification-settings", NOTIFICATION_SETTINGS)
            .icon(Icon::Settings)
            .on_choose(move |window, cx| {
                let settings = Rc::clone(&settings);
                window.defer(cx, move |window, cx| settings(window, cx));
            })
            .entry(),
    );
    entries
}

/// A sidebar channel's menu; `details` shows its details (the host opens it first).
#[must_use]
pub fn channel_entries(
    menu: &ChannelMenu,
    dialogs: &Entity<ChannelDialogs>,
    details: impl Fn(&mut Window, &mut App) + 'static,
    levels: RowLevels,
) -> Vec<MenuEntry> {
    let (workspace, channel) = (menu.workspace, menu.channel);
    let starred = menu.starred;
    let star = item("channel-menu-star", if starred { UNSTAR } else { STAR })
        .on_choose(later(dialogs, move |d, _, cx| {
            d.star(workspace, channel, !starred, cx);
        }))
        .entry();
    let mut moves: Vec<MenuEntry> = menu
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let id = s.id;
            item(format!("channel-menu-section-{i}"), s.name.clone())
                .checked(s.current)
                .on_choose(later(dialogs, move |d, _, cx| {
                    d.place(workspace, channel, Some(id), cx);
                }))
                .entry()
        })
        .collect();
    if !menu.sections.is_empty() {
        moves.push(separator());
    }
    moves.push(
        item("channel-menu-new-section", NEW_SECTION)
            .on_choose(later(dialogs, move |d, window, cx| {
                d.new_section(workspace, Some(channel), window, cx);
            }))
            .entry(),
    );
    if menu.in_section {
        moves.push(
            item("channel-menu-no-section", NO_SECTION)
                .on_choose(later(dialogs, move |d, _, cx| {
                    d.place(workspace, channel, None, cx);
                }))
                .entry(),
        );
    }
    let mut entries = vec![
        star,
        item("channel-menu-move", MOVE_TO).submenu(moves).entry(),
        separator(),
        item("channel-menu-details", DETAILS_ITEM)
            .icon(Icon::InfoCircle)
            .on_choose(details)
            .entry(),
        item("channel-menu-notifications", NOTIFICATIONS)
            .icon(Icon::Bell)
            .submenu(level_entries(levels, dialogs))
            .entry(),
    ];
    let ship = menu.membership;
    if let Some(hidden) = ship.hidden {
        let label = if hidden { SHOW_CHANNEL } else { HIDE_CHANNEL };
        let icon = if hidden { Icon::Eye } else { Icon::EyeOff };
        entries.push(separator());
        let row = item("channel-menu-hide", label)
            .icon(icon)
            .disabled(!ship.hide.enabled)
            .on_choose(later(dialogs, move |d, _, cx| d.hide(channel, !hidden, cx)));
        let row = match ship.hide.reason {
            Some(why) => row.reason(why),
            None => row,
        };
        entries.push(row.entry());
    }
    if let Some(leave) = ship.leave {
        let row = item("channel-menu-leave", LEAVE_CHANNEL)
            .icon(Icon::Logout)
            .destructive()
            .disabled(!leave.enabled)
            .on_choose(later(dialogs, move |d, window, cx| {
                d.leave(workspace, channel, window, cx);
            }));
        let row = match leave.reason {
            Some(why) => row.reason(why),
            None => row,
        };
        if ship.hidden.is_none() {
            entries.push(separator());
        }
        entries.push(row.entry());
    }
    entries
}

/// One of the person's own sections' menu.
#[must_use]
pub fn section_entries(
    id: SectionId,
    name: &str,
    dialogs: &Entity<ChannelDialogs>,
) -> Vec<MenuEntry> {
    let (rename, remove) = (name.to_owned(), name.to_owned());
    vec![
        item("section-menu-rename", RENAME_SECTION)
            .icon(Icon::Pencil)
            .on_choose(later(dialogs, move |d, window, cx| {
                d.rename_section(id, rename.clone(), window, cx);
            }))
            .entry(),
        item("section-menu-remove", REMOVE_SECTION)
            .icon(Icon::Trash)
            .destructive()
            .on_choose(later(dialogs, move |d, window, cx| {
                d.remove_section(id, &remove, window, cx);
            }))
            .entry(),
    ]
}

/// A category's menu: Create channel in it (when the person may create channels; the
/// keyboard's way to the header's +), Collapse or Expand (synced), and New section… (the
/// person's).
#[must_use]
pub fn category_entries(
    workspace: WorkspaceId,
    category: CategoryId,
    collapsed: bool,
    may_create: bool,
    dialogs: &Entity<ChannelDialogs>,
) -> Vec<MenuEntry> {
    let create = may_create.then(|| {
        item("category-menu-create", CREATE_CHANNEL)
            .icon(Icon::Plus)
            .on_choose(later(dialogs, move |d, window, cx| {
                d.create_in(workspace, category, window, cx);
            }))
            .entry()
    });
    create
        .into_iter()
        .chain([
            item(
                "category-menu-fold",
                if collapsed { EXPAND } else { COLLAPSE },
            )
            .on_choose(later(dialogs, move |d, _, cx| {
                d.collapse(category, !collapsed, cx);
            }))
            .entry(),
            item("category-menu-new-section", NEW_SECTION)
                .on_choose(later(dialogs, move |d, window, cx| {
                    d.new_section(workspace, None, window, cx);
                }))
                .entry(),
        ])
        .collect()
}
