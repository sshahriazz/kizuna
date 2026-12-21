//! Making and sharing invites on the invites page (the sample's `admin.invites`): "Create
//! invite" opens a short form, a panel named "New invite" with Expires after and Max uses
//! (starting at the workspace kind's defaults), Cancel and Create; once made, it is said
//! ("Invite ABCD-EFGH-JKMN created"), the new link shows at the top in a copy field ("Invite
//! ABCD-EFGH-JKMN is ready", its button "Copy link") and focus moves to that button; opening the
//! form again puts the link away. A row's menu copies its link or asks to revoke it. A create
//! that fails says why beside the form.

use gpui::{AppContext as _, ClipboardItem, Context, Window};
use kizuna_client_core::backend::Invite;
use kizuna_client_core::backend::invites::{
    EXPIRY_CHOICES, MAX_USES_CHOICES, display_code, invite_link,
};
use kizuna_client_view::admin::invites::InvitesModel;
use kizuna_client_view::admin::words as w;
use kizuna_client_view::workspaces::invite_link::{
    CODE, EXPIRES_AFTER, LINK, MAX_USES, expiry_options, uses_options,
};
use kizuna_session::Intent;
use kizuna_ui_kit::button::{Button, ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::form::{CopyField, setting_row};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{self, Menu, MenuEntry, item, option, select};
use kizuna_ui_kit::overlay::Kind;
use kizuna_ui_kit::prelude::*;

use super::invites::{AT_FORM, InvitesPage};

impl InvitesPage {
    /// "Create invite": opens the form (or, while it is open, nothing more).
    pub(super) fn create_button(&self, model: &InvitesModel, cx: &mut Context<Self>) -> Button {
        let button = button("invite-create-open", w::CREATE_INVITE)
            .icon(Icon::Plus)
            .focusable(&self.stops.create)
            .disabled(!model.may_revoke.yes)
            .on_click(cx.listener(|p, _, window, cx| p.open_form(window, cx)));
        match model.may_revoke.why {
            Some(why) if !model.may_revoke.yes => button.reason(why),
            _ => button,
        }
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = Some(self.feed.model().defaults);
        // A new invite on its way: the last one's link goes (v1).
        self.fresh = None;
        self.changes.failure = None;
        window.focus(&self.stops.expiry, cx);
        cx.notify();
    }

    fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        window.focus(&self.stops.create, cx);
        cx.notify();
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let Some((expiry, uses)) = self.form else {
            return;
        };
        if self.making.is_some() {
            return;
        }
        let intent = Intent::CreateInvite {
            workspace: self.feed.model().workspace,
            expires_in_s: EXPIRY_CHOICES.get(expiry).copied().unwrap_or(0),
            max_uses: MAX_USES_CHOICES.get(uses).copied().unwrap_or(0),
        };
        self.making = self.changes.send_at(AT_FORM, &self.session, intent, cx);
        cx.notify();
    }

    /// The link people share, or its code where the server's address isn't known.
    fn link_of(&self, code: &str, cx: &App) -> (&'static str, String) {
        match self.session.read(cx).server_url() {
            Some(server) => (LINK, invite_link(server, code)),
            None => (CODE, display_code(code)),
        }
    }

    /// `invite` was made: the form closes and its link shows at the top, focus on its Copy.
    pub(super) fn made(&mut self, invite: &Invite, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        let (label, value) = self.link_of(&invite.code, cx);
        let copy = cx.new(|cx| CopyField::new(label, value, cx).button_says(w::COPY_LINK));
        let focus = copy.read(cx).button_focus().clone();
        self.fresh = Some((invite.code.clone(), copy));
        window.focus(&focus, cx);
        let said = w::invite_created(&display_code(&invite.code));
        self.session.update(cx, |s, cx| s.announce(said, false, cx));
    }

    /// The form, while open.
    pub(super) fn form_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (expiry, uses) = self.form?;
        let me = cx.weak_entity();
        let pick = |field: fn(&mut Self) -> &mut usize| {
            let me = me.clone();
            move |i: usize, _: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |p, cx| {
                    *field(p) = i;
                    cx.notify();
                });
            }
        };
        let expires = select(
            "invite-expiry",
            EXPIRES_AFTER,
            expiry_options().into_iter().map(option),
        )
        .value(Some(expiry))
        .focusable(&self.stops.expiry)
        .on_change(pick(|p| &mut p.form.get_or_insert((0, 0)).0));
        let most = select(
            "invite-uses",
            MAX_USES,
            uses_options().into_iter().map(option),
        )
        .value(Some(uses))
        .focusable(&self.stops.uses)
        .on_change(pick(|p| &mut p.form.get_or_insert((0, 0)).1));
        let space = cx.theme().space;
        let cancel = button("invite-cancel", w::CANCEL)
            .variant(ButtonStyle::Secondary)
            .focusable(&self.stops.cancel)
            .on_click(cx.listener(|p, _, window, cx| p.close_form(window, cx)));
        let create = button("invite-create", w::CREATE)
            .focusable(&self.stops.confirm)
            .loading(self.making.is_some())
            .on_click(cx.listener(|p, _, _, cx| p.create(cx)));
        Some(
            section(AT_FORM, w::NEW_INVITE)
                .child(
                    panel()
                        .rows()
                        .child(setting_row("invite-expiry-row", EXPIRES_AFTER).control(expires))
                        .child(setting_row("invite-uses-row", MAX_USES).control(most)),
                )
                .children(self.changes.error_at(AT_FORM, "invite-form-failed"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(space.s2)
                        .child(cancel)
                        .child(create),
                )
                .into_any_element(),
        )
    }

    /// The invite just made, ready to copy.
    pub(super) fn fresh_panel(&self, _: &mut Context<Self>) -> Option<AnyElement> {
        let (code, copy) = self.fresh.as_ref()?;
        let shown = display_code(code);
        let title = format!("{} {shown} {}", w::INVITE, w::INVITE_READY);
        Some(
            div()
                .id("invite-fresh-group")
                .role(Role::Group)
                .aria_label(SharedString::from(w::invite_created(&shown)))
                .child(section("invite-fresh", title).child(panel().child(copy.clone())))
                .into_any_element(),
        )
    }

    /// Row `row`'s menu: Copy link, Revoke invite…, against its actions cell.
    pub(super) fn open_row_menu(
        &mut self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.shown.borrow().get(row).map(|r| r.shown.clone()) else {
            return;
        };
        let Some((table, _, _)) = &self.table else {
            return;
        };
        let table = table.read(cx);
        let Some(bounds) = table.row_bounds(row) else {
            return;
        };
        // The actions column is the last: the menu opens under it.
        let last = table.columns().len().saturating_sub(1);
        let width = table.column_width(last, cx);
        let at = gpui::Bounds::new(
            gpui::point(bounds.right() - width, bounds.top()),
            gpui::size(width, bounds.size.height),
        );
        let me = cx.weak_entity();
        let (copy, revoke) = (me.clone(), me);
        let entries: Vec<MenuEntry> = vec![
            item("invite-copy-link", w::COPY_LINK)
                .icon(Icon::Copy)
                .on_choose(move |_, cx| {
                    let _ = copy.update(cx, |p, cx| p.copy_link(row, cx));
                })
                .entry(),
            item("invite-revoke-row", w::REVOKE_INVITE)
                .icon(Icon::Trash)
                .destructive()
                .on_choose(move |window, cx| {
                    let _ = revoke.update(cx, |p, cx| p.ask_revoke(row, window, cx));
                })
                .entry(),
        ];
        let name = format!("{} {shown}", w::INVITE_ACTIONS);
        self.menu.open(
            Kind::Menu,
            |p: &mut Self| &mut p.menu,
            move |window, cx| Menu::new(name, entries, menu::below(at), window, cx),
            window,
            cx,
        );
    }

    /// Row `row`'s link on the clipboard, and said.
    fn copy_link(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(code) = self.shown.borrow().get(row).map(|r| r.code.clone()) else {
            return;
        };
        let (_, link) = self.link_of(&code, cx);
        cx.write_to_clipboard(ClipboardItem::new_string(link));
        self.session
            .update(cx, |s, cx| s.announce(w::LINK_COPIED, false, cx));
    }
}
