//! What the shell does with people (slice 1.10, "People"): the member list
//! and full profiles in the right panel, profile cards in a popover, your
//! status in a dialog and your presence from your menu on the rail.

use gpui::{AppContext as _, Bounds, Context, Entity, Focusable, Pixels, Window};
use kizuna_client_core::mock;
use kizuna_feature_people::{
    self as people, FullProfile, MemberList, MemberListEvent, Picked, ProfileCard, ProfileEvent,
    StatusEditor, StatusEditorEvent,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Popover, Shape, Side};

use super::{Panel, Route, ShellEvent, ShellView};

impl ShellView {
    /// The members of the channel shown, in the right panel; focus goes to
    /// the list.
    pub(super) fn show_members(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_server_workspace(cx) {
            self.show_soon(super::server_panel::Soon::Members, window, cx);
            return;
        }
        let Route::Channel(channel) = self.route else {
            return;
        };
        let list = cx.new(|cx| MemberList::new(channel, window, cx));
        let events = vec![cx.subscribe_in(
            &list,
            window,
            |view, _, e: &MemberListEvent, window, cx| match *e {
                MemberListEvent::Profile(id, at) => {
                    view.show_profile_card(id, at, Side::After, window, cx);
                }
                MemberListEvent::Close => view.close_panel(window, cx),
            },
        )];
        let focus = list.read(cx).focus_handle(cx);
        self.set_panel(Panel::Members(list), events, cx);
        self.focus_after_render = Some(focus);
    }

    /// `person`'s profile card in a popover by `at`; focus goes into it
    /// and back when it closes.
    pub fn show_profile_card(
        &mut self,
        person: &'static str,
        at: Bounds<Pixels>,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let card = cx.new(|cx| ProfileCard::new(person, cx));
        self.card_person = Some(person);
        let content = card.clone();
        let name = mock::person_by_id(person).name;
        self.profile_card.open(
            Kind::Popover,
            |v: &mut Self| &mut v.profile_card,
            move |window, cx| {
                Popover::new(format!("{name}'s profile"), at, side, content, window, cx)
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&card, window, |view, _, e: &ProfileEvent, window, cx| {
            view.profile_card.close(window, cx);
            view.profile_event(*e, window, cx);
        });
        self.profile_card.keep(picked);
    }

    /// The profile card that is open.
    #[must_use]
    pub fn profile_card(&self) -> Option<&'static str> {
        self.card_person.filter(|_| self.profile_card.is_open())
    }

    fn profile_event(&mut self, event: ProfileEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ProfileEvent::Message(id) => self.start_dm(&[id], window, cx),
            ProfileEvent::FullProfile(id) => self.show_full_profile(id, window, cx),
            ProfileEvent::EditStatus => self.open_status_editor(window, cx),
            ProfileEvent::Close => self.close_panel(window, cx),
        }
    }

    /// `person`'s full profile in the right panel; focus goes to its first
    /// action.
    pub fn show_full_profile(
        &mut self,
        person: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let profile = cx.new(|cx| FullProfile::new(person, cx));
        let events =
            vec![
                cx.subscribe_in(&profile, window, |view, _, e: &ProfileEvent, window, cx| {
                    view.profile_event(*e, window, cx)
                }),
            ];
        let focus = profile.read(cx).focus_handle(cx);
        self.set_panel(Panel::Profile(profile), events, cx);
        self.focus_after_render = Some(focus);
    }

    /// "Set a status": the status editor in a dialog. Save (or Enter in
    /// the field) sets it; "Clear status" takes it off.
    pub fn open_status_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| StatusEditor::new(window, cx));
        let content = editor.clone();
        let has_status = people::me(cx).status.is_some();
        let dialog = self.status_dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.status_dialog,
            move |window, cx| {
                let mut d = Dialog::new("Set a status", Shape::Centre, cx).content(content.clone());
                if has_status {
                    d = d.action(
                        DialogAction::new("clear", "Clear status", ButtonStyle::Secondary),
                        cx,
                    );
                }
                let d = d
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary),
                        cx,
                    )
                    .action(DialogAction::new("save", "Save", ButtonStyle::Primary), cx);
                let field = content.read(cx).focus_handle(cx);
                window.focus(&field, cx);
                d
            },
            window,
            cx,
        );
        let draft = editor.clone();
        let acted = cx.subscribe_in(&dialog, window, move |_, _, e: &DialogEvent, _, cx| {
            let DialogEvent::Action(action) = e;
            match action.as_ref() {
                "save" => {
                    let status = draft.read(cx).draft(cx);
                    people::set_status(status, cx);
                }
                "clear" => people::set_status(None, cx),
                _ => {}
            }
        });
        let submitted = cx.subscribe_in(
            &editor,
            window,
            |view, editor, _: &StatusEditorEvent, window, cx| {
                let status = editor.read(cx).draft(cx);
                people::set_status(status, cx);
                view.status_dialog.close(window, cx);
                cx.notify();
            },
        );
        self.status_dialog.keep(acted);
        self.status_dialog.keep(submitted);
    }

    /// Whether the status dialog is open.
    #[must_use]
    pub fn status_dialog_open(&self) -> bool {
        self.status_dialog.is_open()
    }

    /// A pick in your menu: presence and status, your profile, signing out.
    pub(super) fn me_menu_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match people::pick(id, cx) {
            Picked::Done => cx.notify(),
            Picked::EditStatus => self.open_status_editor(window, cx),
            Picked::Profile => self.show_full_profile(mock::ME, window, cx),
            Picked::Other => {
                if id == "settings" {
                    self.open_settings(None, window, cx);
                } else if id == "dnd:schedule" {
                    self.open_dnd_schedule(window, cx);
                } else if id == "sign-out" {
                    self.confirm(kizuna_feature_overlays::Confirm::SignOut, window, cx);
                } else if id == "dev:screens" {
                    cx.emit(ShellEvent::GoToScreen);
                } else {
                    #[cfg(feature = "dev-tools")]
                    if let Some(outcome) = crate::dev::launch_pick(id) {
                        // The window replays it (it owns the launch screen).
                        window.dispatch_action(crate::dev::replay_launch_action(outcome), cx);
                    } else if crate::dev::pick(id, cx) {
                        cx.notify();
                    }
                }
            }
        }
    }

    /// The right panel's member list, when it shows.
    #[must_use]
    pub fn members(&self) -> Option<&Entity<MemberList>> {
        match &self.panel {
            Panel::Members(m) => Some(m),
            _ => None,
        }
    }

    /// Whose full profile the right panel shows.
    #[must_use]
    pub fn full_profile(&self, cx: &gpui::App) -> Option<&'static str> {
        match &self.panel {
            Panel::Profile(p) => Some(p.read(cx).person()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use kizuna_feature_messaging::MessagePaneEvent;

    use super::super::views::tests::{focused, key, open, press, tab_to};
    use super::*;

    #[gpui::test]
    fn members_open_profiles_and_a_dm(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        tab_to(&view, cx, "button:Members, 14");
        assert_eq!(press(&view, cx, "enter"), "list:Members");
        let list = view
            .read_with(cx, |v, _| v.members().cloned())
            .expect("members");
        assert_eq!(list.read_with(cx, |l, _| l.total()), 14);

        // ↓ to Elena (Ada, the owner, is first); Enter: her card.
        key(&view, cx, "down");
        assert_eq!(press(&view, cx, "enter"), "button:Message");
        assert_eq!(view.read_with(cx, |v, _| v.profile_card()), Some("elena"));
        assert!(cx.debug_bounds("people.profile-card:populated").is_some());

        // Esc: closed, back on the list.
        assert_eq!(key(&view, cx, "escape"), "list:Members");
        assert_eq!(view.read_with(cx, |v, _| v.profile_card()), None);

        // Again, then "View full profile": it takes the panel.
        press(&view, cx, "enter");
        key(&view, cx, "tab");
        assert_eq!(press(&view, cx, "enter"), "button:Message");
        assert_eq!(
            view.read_with(cx, |v, cx| v.full_profile(cx)),
            Some("elena")
        );
        assert!(cx.debug_bounds("people.profile:populated").is_some());

        // "Message": the DM with her, focus in its composer.
        assert_eq!(press(&view, cx, "enter"), "composer");
        let Route::Dm(id) = view.read_with(cx, |v, _| v.route()) else {
            panic!("not a DM");
        };
        assert_eq!(mock::dm_by_id(id).with, ["elena"]);
    }

    #[gpui::test]
    fn a_messages_author_shows_their_card(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let pane = view.read_with(cx, |v, _| v.pane().clone());
        let priya = pane.read_with(cx, |p, _| {
            p.log()
                .messages
                .iter()
                .rev()
                .find(|m| m.author == "priya" && m.thread.is_some())
                .map(|m| m.id)
                .unwrap()
        });
        cx.update(|window, cx| pane.update(cx, |p, cx| p.go_to(priya, window, cx)));
        cx.run_until_parked();
        // Message actions → View profile.
        press(&view, cx, "enter");
        key(&view, cx, "end");
        key(&view, cx, "up");
        assert_eq!(press(&view, cx, "enter"), "button:Message");
        assert_eq!(view.read_with(cx, |v, _| v.profile_card()), Some("priya"));
        assert_eq!(key(&view, cx, "escape"), "messages");

        // A click on the name does the same.
        let at = cx
            .debug_bounds(Box::leak(format!("author-{priya}").into_boxed_str()))
            .expect("the author's name");
        cx.simulate_click(at.center(), gpui::Modifiers::none());
        assert_eq!(view.read_with(cx, |v, _| v.profile_card()), Some("priya"));
        let _ = MessagePaneEvent::ShowMembers;
    }

    #[gpui::test]
    fn your_menu_sets_presence_and_status(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        tab_to(&view, cx, "button:You");

        // Your menu: "Edit status…" first; Enter opens the editor.
        press(&view, cx, "enter");
        assert_eq!(press(&view, cx, "enter"), "field:Status");
        assert!(view.read_with(cx, |v, _| v.status_dialog_open()));
        key(&view, cx, "secondary-a");
        cx.simulate_input("Lunch");
        key(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| !v.status_dialog_open()));
        let status = cx.update(|_, cx| people::me(cx).status).expect("a status");
        assert_eq!(status.text.as_ref(), "Lunch");
        assert_eq!(focused(&view, cx), "button:You", "back on your avatar");

        // Do not disturb, for 30 minutes (its submenu).
        press(&view, cx, "enter");
        for _ in 0..4 {
            key(&view, cx, "down");
        }
        key(&view, cx, "right");
        press(&view, cx, "enter");
        let me = cx.update(|_, cx| people::me(cx));
        assert_eq!(me.presence, mock::Presence::DoNotDisturb);
        assert_eq!(me.dnd_until.as_deref(), Some("11:50"));

        // "View profile": yours, in the panel.
        press(&view, cx, "enter");
        // Its place among your menu's first items (presence and you).
        let at = cx
            .update(|_, cx| {
                people::presence_items(cx)
                    .iter()
                    .position(|i| i.id.as_ref() == "profile")
            })
            .expect("a View profile item");
        key(&view, cx, "home");
        for _ in 0..at {
            key(&view, cx, "down");
        }
        assert_eq!(press(&view, cx, "enter"), "button:Set a status");
        assert_eq!(
            view.read_with(cx, |v, cx| v.full_profile(cx)),
            Some(mock::ME)
        );
    }
}
