//! What a browser row does: its action (join, show, hide, leave), pressing it, and its menu.

use gpui::{Context, Pixels, Point, Window};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::channels::words::CHANNEL_ACTIONS;
use kizuna_client_view::channels::{BrowseRow, RowAction};
use kizuna_session::Outcome;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self as kit_menu, Menu, item};
use kizuna_ui_kit::overlay::Kind;
use kizuna_ui_kit::prelude::*;

use super::BrowseScreen;
use crate::ChannelsEvent;

/// The icon of a row's `action`.
pub(super) const fn icon_of(action: RowAction) -> Icon {
    match action {
        RowAction::Join => Icon::Plus,
        RowAction::Leave => Icon::Logout,
        RowAction::Hide => Icon::EyeOff,
        RowAction::Show => Icon::Eye,
    }
}

impl BrowseScreen {
    /// `row`'s action: join, show, hide or leave (a private one asks first).
    pub(super) fn act(&mut self, row: &BrowseRow, window: &mut Window, cx: &mut Context<Self>) {
        let channel = row.id;
        let intent = match row.action {
            Some(RowAction::Join) => ConversationIntent::JoinChannel { channel },
            Some(RowAction::Show) => ConversationIntent::HideChannel {
                channel,
                hidden: false,
            },
            Some(RowAction::Hide) => ConversationIntent::HideChannel {
                channel,
                hidden: true,
            },
            Some(RowAction::Leave) if row.private => {
                let workspace = self.workspace;
                self.dialogs
                    .update(cx, |d, cx| d.leave(workspace, channel, window, cx));
                return;
            }
            Some(RowAction::Leave) => ConversationIntent::LeaveChannel { channel },
            None => return,
        };
        if let Outcome::Sent(id) = self.intent(intent, cx) {
            self.pending.push((id, channel));
            self.args.busy.push(channel);
            self.set_args(cx);
        }
    }

    /// A row pressed (or Enter): open a channel in your sidebar, else its action.
    pub(super) fn pressed(&mut self, row: &BrowseRow, window: &mut Window, cx: &mut Context<Self>) {
        if row.opens {
            cx.emit(ChannelsEvent::Open {
                workspace: self.workspace,
                channel: row.id,
            });
        } else if matches!(row.action, Some(RowAction::Join | RowAction::Show)) {
            self.act(row, window, cx);
        }
    }

    /// Row `index`'s menu (its action, disabled with the reason where it can't be done), at
    /// `at` (the pointer) or under the focused row.
    pub(super) fn open_menu(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.feed.model().rows.get(index).cloned() else {
            return;
        };
        let Some(action) = row.action else { return };
        let screen = cx.weak_entity();
        let name = format!("{CHANNEL_ACTIONS}: #{}", row.name);
        let choice = row.action_choice;
        let acting = row.clone();
        let entry = item("browse-menu-action", action.label())
            .icon(icon_of(action))
            .disabled(!choice.enabled || row.busy)
            .on_choose(move |window, cx| {
                let (screen, acting) = (screen.clone(), acting.clone());
                // Once the menu has closed (a private channel's Leave asks first).
                window.defer(cx, move |window, cx| {
                    screen.update(cx, |s, cx| s.act(&acting, window, cx)).ok();
                });
            });
        let entry = match choice.reason {
            Some(why) => entry.reason(why),
            None => entry,
        };
        let entries = vec![entry.entry()];
        let place = match at {
            Some(at) => kit_menu::at_pointer(at),
            None => kit_menu::below(self.row_bounds.get()),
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
