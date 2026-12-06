//! The Overlays screens in the shell (slice 1.10):
//!
//! - **Quick switcher** (⌘K, or Search in the sidebar): "Go to" a channel,
//!   a DM or a person (their DM, started if new).
//! - **Search** (⌘F): messages, with filters; Enter jumps to the message.
//! - **Emoji picker**: the composer's Emoji button, or "More emoji…" in a
//!   message's quick reactions; the pick goes into the composer or onto the
//!   message.
//! - **Invite**, **Create channel / category**: the workspace menu, in a
//!   dialog. In a real workspace (also its own "Invite people" button) the
//!   invite dialog makes the server's link, closed with Done; made-up
//!   workspaces keep the sample form and "Send invites". A real
//!   workspace's Create asks the server and closes once made (slice 5.1;
//!   a category's "+" chooses that category); a made-up one's confirms
//!   with a toast.
//! - **Confirmations**: leaving the workspace, signing out.
//!
//! One dialog at a time: they share the shell's `dialog` slot.

use gpui::{
    AppContext as _, Bounds, Context, Entity, Focusable, Pixels, SharedString, WeakEntity, Window,
};
use kizuna_client_core::mock;
use kizuna_feature_messaging::{EmojiFor, MessagePane};
use kizuna_feature_notifications::InboxTarget;
use kizuna_feature_overlays::{
    CANCEL, CREATE, Confirm, CreateChannel, CreateEvent, CreateKind, EmojiEvent, EmojiPicker,
    InviteForm, QuickSwitcher, QuickSwitcherEvent, SearchEvent, SearchOverlay, Target,
    confirm_dialog,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::overlay::{
    Dialog, DialogAction, DialogEvent, Kind, Popover, Shape, Side, Toast,
};

use super::{Route, ShellEvent, ShellView};

/// What the shell's dialog shows.
#[derive(Clone)]
pub enum Overlay {
    Switcher(Entity<QuickSwitcher>),
    Search(Entity<SearchOverlay>),
    Invite(Entity<InviteForm>),
    Create(Entity<CreateChannel>),
    Confirm(Confirm),
}

impl ShellView {
    /// What the shell's dialog shows, while it is open.
    #[must_use]
    pub fn overlay(&self) -> Option<&Overlay> {
        self.dialog
            .is_open()
            .then_some(self.dialog_for.as_ref())
            .flatten()
    }

    /// Opens `dialog` in the shell's dialog slot (closing any other) for
    /// `what`; `act` gets its actions. Focus goes to `focus`, or the
    /// dialog's first action. Returns the dialog (to change its actions).
    fn open_dialog(
        &mut self,
        what: Overlay,
        build: impl FnOnce(&mut Window, &mut Context<Dialog>) -> Dialog + 'static,
        focus: Option<gpui::FocusHandle>,
        act: impl Fn(&mut Self, &str, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Dialog> {
        let dialog = self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let d = build(window, cx);
                match &focus {
                    Some(f) => window.focus(f, cx),
                    None => d.focus_initial(window, cx),
                }
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe_in(
            &dialog,
            window,
            move |view, _, e: &DialogEvent, window, cx| {
                let DialogEvent::Action(action) = e;
                act(view, action, window, cx);
            },
        );
        self.dialog.keep(acted);
        self.dialog_for = Some(what);
        dialog
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.close(window, cx);
        self.dialog_for = None;
        cx.notify();
    }

    /// ⌘K: "Go to" a channel, a DM or a person.
    pub fn open_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let switcher = cx.new(|cx| QuickSwitcher::new(window, cx));
        let content = switcher.clone();
        let field = switcher.read(cx).focus_handle(cx);
        self.open_dialog(
            Overlay::Switcher(switcher.clone()),
            move |_, cx| Dialog::new("Go to", Shape::Centre, cx).content(content),
            Some(field),
            |_, _, _, _| {},
            window,
            cx,
        );
        let chosen = cx.subscribe_in(
            &switcher,
            window,
            |view, _, e: &QuickSwitcherEvent, window, cx| {
                let QuickSwitcherEvent::Open(target) = *e;
                view.close_dialog(window, cx);
                match target {
                    Target::Channel(id) => view.go(Route::Channel(id), window, cx),
                    Target::Dm(id) => view.go(Route::Dm(id), window, cx),
                    Target::Person(id) => view.start_dm(&[id], window, cx),
                }
            },
        );
        self.dialog.keep(chosen);
    }

    /// ⌘F: search messages (starting from `query`).
    pub fn open_message_search(
        &mut self,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let search = cx.new(|cx| SearchOverlay::new(query, window, cx));
        let content = search.clone();
        let field = search.read(cx).focus_handle(cx);
        self.open_dialog(
            Overlay::Search(search.clone()),
            move |_, cx| Dialog::new("Search", Shape::Centre, cx).content(content),
            Some(field),
            |_, _, _, _| {},
            window,
            cx,
        );
        let jumped = cx.subscribe_in(&search, window, |view, _, e: &SearchEvent, window, cx| {
            let SearchEvent::Jump { channel, message } = *e;
            view.close_dialog(window, cx);
            view.open_target(
                InboxTarget::Channel {
                    channel,
                    message: Some(message),
                },
                window,
                cx,
            );
        });
        self.dialog.keep(jumped);
    }

    /// Workspace menu → Invite people: a real workspace's link comes from
    /// the server; a made-up one's form is the sample.
    pub fn open_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = self.server_workspace(cx) {
            self.open_server_invite(&workspace, window, cx);
            return;
        }
        let form = cx.new(|cx| InviteForm::new(window, cx));
        let content = form.clone();
        let first = form.read(cx).focus_handle(cx);
        let sent = form.clone();
        self.open_dialog(
            Overlay::Invite(form),
            move |_, cx| {
                Dialog::new("Invite people", Shape::Centre, cx)
                    .content(content)
                    .action(
                        DialogAction::new(CANCEL, "Cancel", ButtonStyle::Secondary),
                        cx,
                    )
                    .action(
                        DialogAction::new("send", "Send invites", ButtonStyle::Primary),
                        cx,
                    )
            },
            Some(first),
            move |view, action, window, cx| {
                if action == "send" {
                    let count = sent.read(cx).invitees().len();
                    let message = match count {
                        0 => "No one to invite yet: the link is ready to share".to_owned(),
                        1 => "1 invite sent".to_owned(),
                        n => format!("{n} invites sent"),
                    };
                    view.toast(Toast::success(message), window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// A real workspace's invite link. There is nothing to send (inviting
    /// by username comes later), so the dialog has only Done.
    fn open_server_invite(
        &mut self,
        workspace: &kizuna_session::Workspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| InviteForm::for_workspace(workspace, window, cx));
        let content = form.clone();
        let first = form.read(cx).focus_handle(cx);
        self.open_dialog(
            Overlay::Invite(form),
            move |_, cx| {
                Dialog::new("Invite people", Shape::Centre, cx)
                    .content(content)
                    .action(
                        DialogAction::new(CANCEL, "Done", ButtonStyle::Secondary),
                        cx,
                    )
            },
            Some(first),
            |_, _, _, _| {},
            window,
            cx,
        );
    }

    /// A category's "+" (slice 5.1): Create channel with `category`
    /// (its id) chosen. A real workspace's form asks the server (and
    /// honours `category`); a made-up one's is the sample.
    pub fn open_create_in(
        &mut self,
        kind: CreateKind,
        category: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(workspace) = self.server_workspace(cx) {
            let category = category.map(|c| c.to_string());
            self.open_server_create(&workspace, kind, category, window, cx);
            return;
        }
        self.open_sample_create(kind, window, cx);
    }

    /// Workspace menu → Create channel / Create category.
    pub fn open_create(&mut self, kind: CreateKind, window: &mut Window, cx: &mut Context<Self>) {
        self.open_create_in(kind, None, window, cx);
    }

    /// A made-up workspace's form: Create confirms with a toast.
    fn open_sample_create(
        &mut self,
        kind: CreateKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| CreateChannel::new(kind, window, cx));
        let content = form.clone();
        let first = form.read(cx).focus_handle(cx);
        let made = form.clone();
        self.open_dialog(
            Overlay::Create(form.clone()),
            move |_, cx| {
                Dialog::new(kind_title(kind), Shape::Centre, cx)
                    .content(content)
                    .action(
                        DialogAction::new(CANCEL, "Cancel", ButtonStyle::Secondary),
                        cx,
                    )
                    .action(
                        DialogAction::new("create", "Create", ButtonStyle::Primary),
                        cx,
                    )
            },
            Some(first),
            move |view, action, window, cx| {
                if action == "create" {
                    view.created(&made, window, cx);
                }
            },
            window,
            cx,
        );
        // Enter in the name field creates too (when the name is valid).
        let submitted =
            cx.subscribe_in(&form, window, |view, form, e: &CreateEvent, window, cx| {
                if *e == CreateEvent::Submit && form.read(cx).valid(cx) {
                    view.created(form, window, cx);
                    view.close_dialog(window, cx);
                }
            });
        self.dialog.keep(submitted);
    }

    /// A real workspace's form. The server makes it, so Create keeps the
    /// dialog open while it does (and while the form says why it refused);
    /// Create follows the form (unavailable until the name is right,
    /// "Creating…" meanwhile). Made, the dialog closes; the sidebar opens
    /// the new channel.
    fn open_server_create(
        &mut self,
        workspace: &kizuna_session::Workspace,
        kind: CreateKind,
        category: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| CreateChannel::for_workspace(workspace, kind, category, window, cx));
        let content = form.clone();
        let first = form.read(cx).focus_handle(cx);
        let create = form.read(cx).create_action(cx);
        let pressed = form.clone();
        let dialog = self.open_dialog(
            Overlay::Create(form.clone()),
            move |_, cx| {
                Dialog::new(kind_title(kind), Shape::Centre, cx)
                    .content(content)
                    .action(
                        DialogAction::new(CANCEL, "Cancel", ButtonStyle::Secondary),
                        cx,
                    )
                    .action(create, cx)
            },
            Some(first),
            move |_, action, _, cx| {
                if action == CREATE {
                    pressed.update(cx, |f, cx| f.create(cx));
                }
            },
            window,
            cx,
        );
        // Create follows the form: the name, who may, busy.
        let dialog = dialog.downgrade();
        let synced = cx.observe(&form, move |_, form, cx| {
            let create = form.read(cx).create_action(cx);
            dialog
                .update(cx, |d, cx| d.update_action(CREATE, |_| create, cx))
                .ok();
        });
        self.dialog.keep(synced);
        let closed = cx.subscribe_in(&form, window, |view, _, e: &CreateEvent, window, cx| {
            if *e == CreateEvent::Done {
                view.close_dialog(window, cx);
            }
        });
        self.dialog.keep(closed);
    }

    fn created(
        &mut self,
        form: &Entity<CreateChannel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(made) = form.read(cx).result(cx) else {
            return;
        };
        let message = match made.kind {
            CreateKind::Channel => format!("Created #{}", made.name),
            CreateKind::Category => format!("Created the {} category", made.name),
        };
        self.toast(Toast::success(message), window, cx);
    }

    /// Asks `kind`; on yes, does it.
    pub fn confirm(&mut self, kind: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dialog(
            Overlay::Confirm(kind),
            move |window, cx| confirm_dialog(kind, window, cx),
            None,
            move |view, action, window, cx| {
                if action == kind.action_id() {
                    view.confirmed(kind, window, cx);
                }
            },
            window,
            cx,
        );
    }

    fn confirmed(&mut self, kind: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            Confirm::SignOut => cx.emit(ShellEvent::SignOut),
            Confirm::LeaveWorkspace(id) => self.leave_workspace(id, window, cx),
            Confirm::LeaveChannel(_) | Confirm::ArchiveChannel(_) | Confirm::RevokeInvite => {}
        }
    }

    /// Takes workspace `id` off the rail (not the last one) and switches to
    /// the first left.
    fn leave_workspace(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspaces.len() < 2 {
            return;
        }
        // Leaving a real workspace is the server's (a later slice): only
        // made-up ones come off here.
        let Some(at) = self
            .workspaces
            .iter()
            .position(|w| w.id == id && w.source != super::workspaces::Source::Server)
        else {
            return;
        };
        let left = self.workspaces.remove(at);
        self.workspace = self.workspaces[0].id.clone();
        self.rail = super::rail::list(&self.workspaces, &self.workspace, cx);
        self.save_order(cx);
        self.toast(Toast::new(format!("You left {}", left.name)), window, cx);
    }

    fn toast(&mut self, toast: Toast, window: &mut Window, cx: &mut Context<Self>) {
        self.toaster.update(cx, |t, cx| {
            t.push(toast, window, cx);
        });
        cx.notify();
    }

    /// The toasts shown, oldest first (tests).
    #[must_use]
    pub fn toasts(&self, cx: &gpui::App) -> Vec<SharedString> {
        self.toaster
            .read(cx)
            .messages()
            .into_iter()
            .map(|(m, _)| m)
            .collect()
    }

    /// The full emoji picker next to `at`, for `what` in `pane`.
    pub(super) fn open_emoji(
        &mut self,
        pane: WeakEntity<MessagePane>,
        what: EmojiFor,
        at: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picker = cx.new(|cx| EmojiPicker::new(window, cx));
        let content = picker.clone();
        let side = match what {
            EmojiFor::Composer => Side::Above,
            EmojiFor::Reaction(_) => Side::Below,
        };
        self.emoji.open(
            Kind::Popover,
            |v: &mut Self| &mut v.emoji,
            move |window, cx| Popover::new("Emoji", at, side, content, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(
            &picker,
            window,
            move |view, _, e: &EmojiEvent, window, cx| {
                let EmojiEvent::Pick(emoji) = e;
                view.emoji.close(window, cx);
                let Some(pane) = pane.upgrade() else { return };
                match what {
                    EmojiFor::Composer => {
                        pane.update(cx, |p, cx| p.insert_emoji(emoji, window, cx));
                    }
                    EmojiFor::Reaction(id) => pane.update(cx, |p, cx| p.react(id, emoji, cx)),
                }
            },
        );
        self.emoji.keep(picked);
    }

    /// Whether the emoji picker is open.
    #[must_use]
    pub fn emoji_open(&self) -> bool {
        self.emoji.is_open()
    }

    /// Closes the overlays (Developer → Go to a screen).
    pub(super) fn close_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.close(window, cx);
        self.dialog_for = None;
        self.emoji.close(window, cx);
    }

    /// The workspace that is open (one of the mock's).
    pub(super) fn workspace_id(&self) -> Option<&'static str> {
        mock::WORKSPACES
            .iter()
            .find(|w| w.id == self.workspace.as_ref())
            .map(|w| w.id)
    }
}

fn kind_title(kind: CreateKind) -> &'static str {
    match kind {
        CreateKind::Channel => "Create a channel",
        CreateKind::Category => "Create a category",
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::super::views::tests::{focused, key, open, press};
    use super::*;

    /// ⌘K, type, Enter: there.
    #[gpui::test]
    fn the_quick_switcher_goes_to_a_channel(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.simulate_keystrokes("secondary-k");
        cx.run_until_parked();
        assert!(matches!(
            view.read_with(cx, |v, _| v.overlay().cloned()),
            Some(Overlay::Switcher(_))
        ));
        assert!(
            cx.debug_bounds("overlays.quick-switcher:populated")
                .is_some()
        );
        cx.simulate_input("general");
        key(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()));
        assert_eq!(
            view.read_with(cx, |v, _| v.route()),
            Route::Channel("general")
        );
    }

    /// ⌘F opens search; Esc closes it, focus back where it was.
    #[gpui::test]
    fn search_opens_and_closes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let before = focused(&view, cx);
        cx.simulate_keystrokes("secondary-f");
        cx.run_until_parked();
        assert!(matches!(
            view.read_with(cx, |v, _| v.overlay().cloned()),
            Some(Overlay::Search(_))
        ));
        assert!(cx.debug_bounds("overlays.search:populated").is_some());
        key(&view, cx, "escape");
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()));
        assert_eq!(focused(&view, cx), before);
    }

    /// The wheel over the invite dialog's list of people scrolls it.
    #[gpui::test]
    fn the_invite_list_scrolls_with_the_wheel(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.simulate_resize(gpui::size(gpui::px(900.0), gpui::px(520.0)));
        cx.run_until_parked();
        // As in the app: from the workspace menu, which fades out.
        cx.update(|_, cx| cx.set_reduce_motion(false));
        view.update_in(cx, |v, window, cx| v.open_header_menu(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").expect("a key"),
        });
        cx.run_until_parked();
        let first = kizuna_feature_overlays::mock::CANDIDATES[0].username;
        let selector: &'static str = Box::leak(format!("candidate-{first}").into_boxed_str());
        let before = cx.debug_bounds(selector).expect("first person drawn");
        let dialog = cx.debug_bounds("dialog").expect("the dialog");
        let form = cx.debug_bounds("invite-form").expect("the form");
        // A trackpad swipe: the pointer arrives, then the swipe's phases.
        let at = before.center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        for phase in [
            gpui::TouchPhase::Started,
            gpui::TouchPhase::Moved,
            gpui::TouchPhase::Moved,
            gpui::TouchPhase::Ended,
        ] {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(-40.0))),
                touch_phase: phase,
                ..Default::default()
            });
        }
        cx.run_until_parked();
        let after = cx.debug_bounds(selector).expect("still drawn");
        assert!(
            after.origin.y < before.origin.y - gpui::px(50.0),
            "the list scrolled: {before:?} -> {after:?}"
        );
        // Only the list: the dialog's body (taller than this window) stays
        // put, and the dialog keeps its size and place.
        assert_eq!(cx.debug_bounds("invite-form"), Some(form), "the body held");
        assert_eq!(cx.debug_bounds("dialog"), Some(dialog), "the dialog held");
    }

    /// The workspace menu's Invite, Create channel and Leave workspace.
    #[gpui::test]
    fn the_workspace_menu_opens_its_dialogs(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"invite".into(), window, cx)
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("overlays.invite:populated").is_some());

        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"create-channel".into(), window, cx);
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("overlays.create-channel:populated")
                .is_some()
        );
        cx.simulate_input("plan-2027");
        key(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()));
        assert_eq!(
            view.read_with(cx, |v, cx| v.toasts(cx)),
            vec![SharedString::from("Created #plan-2027")]
        );

        let names = view.read_with(cx, |v, _| v.workspace_names().len());
        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"leave".into(), window, cx)
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("overlays.confirm:populated").is_some());
        // Focus starts on Cancel: Tab to Leave, Enter.
        assert_eq!(focused(&view, cx), "button:Cancel");
        cx.update(|window, cx| window.focus_next(cx));
        press(&view, cx, "enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.workspace_names().len()),
            names - 1
        );
    }

    /// A real workspace's Create channel: the live form, which asks the
    /// server and closes once made (no toast); a sample keeps the sample.
    #[gpui::test]
    fn a_real_workspace_creates_on_the_server(cx: &mut TestAppContext) {
        use std::time::Duration;

        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let session = cx.update(|cx| {
            let mut backend = kizuna_session::MockBackend::connected();
            backend.set_workspace_policy(kizuna_session::WorkspacePolicy {
                admins_only: true,
                may_create: true,
            });
            kizuna_session::init_as_server(Box::new(backend), cx)
        });
        let (view, cx) = cx.add_window_view(|window, cx| ShellView::new(None, window, cx));
        cx.simulate_resize(gpui::size(gpui::px(1440.0), gpui::px(900.0)));
        session.update(cx, |s, cx| {
            s.create_workspace("Book club", kizuna_session::WorkspaceKind::Team, cx);
        });
        let answer = |cx: &mut gpui::VisualTestContext| {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        };
        answer(cx);
        let workspace = view
            .read_with(cx, |v, cx| v.server_workspace(cx))
            .expect("the real workspace is open");
        let create_form = |view: &Entity<ShellView>, cx: &mut gpui::VisualTestContext| match view
            .read_with(cx, |v, _| v.overlay().cloned())
        {
            Some(Overlay::Create(form)) => form,
            _ => panic!("the create dialog"),
        };

        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"create-channel".into(), window, cx);
        });
        answer(cx);
        let form = create_form(&view, cx);
        assert!(form.read_with(cx, |f, _| f.is_live()));
        assert!(
            cx.debug_bounds("overlays.create-channel:populated")
                .is_some()
        );
        assert_eq!(focused(&view, cx), "field:Channel name");
        let create = |view: &Entity<ShellView>, cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |v, cx| {
                v.dialog
                    .view()
                    .and_then(|d| d.read(cx).action_state(CREATE).cloned())
            })
            .expect("the dialog's Create")
        };
        // The dialog's Create follows the form.
        assert!(create(&view, cx).disabled, "no name yet");
        cx.simulate_input("general");
        cx.run_until_parked();
        assert!(create(&view, cx).disabled, "taken");
        for _ in 0..7 {
            cx.simulate_keystrokes("backspace");
        }
        cx.simulate_input("plan-2027");
        cx.run_until_parked();
        assert!(create(&view, cx).available() && create(&view, cx).keeps_open);
        // Pressed (from the footer): busy, still open.
        view.update_in(cx, |v, window, cx| {
            let dialog = v.dialog.view().expect("open");
            dialog.update(cx, |d, cx| d.focus_initial(window, cx));
        });
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "button:Cancel");
        cx.update(|window, cx| window.focus_next(cx));
        press(&view, cx, "enter");
        assert!(form.read_with(cx, |f, _| f.creating()), "busy, still open");
        assert!(view.read_with(cx, |v, _| v.overlay().is_some()));
        let busy = create(&view, cx);
        assert!(busy.loading && busy.label.as_ref() == "Creating…");
        answer(cx);
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()), "closed");
        assert!(
            view.read_with(cx, |v, cx| v.toasts(cx)).is_empty(),
            "no toast"
        );
        let made = session.read_with(cx, |s, _| {
            s.channels()
                .get(&workspace.id)
                .is_some_and(|l| l.channel_named("plan-2027").is_some())
        });
        assert!(made);

        // Enter in the name field creates too; Cancel closes.
        view.update_in(cx, |v, window, cx| {
            v.open_create_in(CreateKind::Channel, None, window, cx);
        });
        answer(cx);
        let form = create_form(&view, cx);
        cx.simulate_input("plans");
        key(&view, cx, "enter");
        assert!(form.read_with(cx, |f, _| f.creating()));
        answer(cx);
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()));
        view.update_in(cx, |v, window, cx| {
            v.open_create_in(CreateKind::Category, None, window, cx);
        });
        answer(cx);
        view.update_in(cx, |v, window, cx| {
            let dialog = v.dialog.view().expect("open");
            dialog.update(cx, |d, cx| d.focus_initial(window, cx));
        });
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "button:Cancel");
        press(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| v.overlay().is_none()));

        // A sample: the sample form.
        let sample = view.read_with(cx, |v, _| {
            v.workspaces
                .iter()
                .find(|w| w.source != super::super::workspaces::Source::Server)
                .map(|w| w.id.clone())
                .expect("a sample")
        });
        view.update(cx, |v, cx| v.choose_workspace(sample, cx));
        cx.run_until_parked();
        view.update_in(cx, |v, window, cx| {
            v.open_create_in(CreateKind::Channel, Some("social".into()), window, cx);
        });
        cx.run_until_parked();
        let form = create_form(&view, cx);
        assert!(!form.read_with(cx, |f, _| f.is_live()));
    }

    /// The composer's Emoji button: the full picker; a pick goes in the
    /// composer.
    #[gpui::test]
    fn the_emoji_picker_fills_the_composer(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let pane = view.read_with(cx, |v, _| v.pane.downgrade());
        let at = Bounds::new(
            gpui::point(gpui::px(400.0), gpui::px(800.0)),
            gpui::size(gpui::px(24.0), gpui::px(24.0)),
        );
        view.update_in(cx, |v, window, cx| {
            v.open_emoji(pane, EmojiFor::Composer, at, window, cx)
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.emoji_open()));
        assert!(cx.debug_bounds("overlays.emoji:populated").is_some());
        // Enter picks the highlighted emoji.
        press(&view, cx, "enter");
        assert!(!view.read_with(cx, |v, _| v.emoji_open()));
        let text = view.read_with(cx, |v, cx| {
            v.pane.read(cx).composer().read(cx).editor().plain_text()
        });
        assert!(!text.is_empty(), "an emoji went in");
    }

    /// Scrolling the list moves only the list: the dialog around it (which
    /// fits this window, so its body has nothing to scroll) kept flipping
    /// between two heights, its title jumping, on every wheel step.
    #[gpui::test]
    fn scrolling_the_invite_list_leaves_the_dialog_still(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        cx.run_until_parked();
        cx.update(|_, cx| cx.set_reduce_motion(false));
        view.update_in(cx, |v, window, cx| {
            v.workspace_action(&"invite".into(), window, cx);
        });
        cx.run_until_parked();
        let first = kizuna_feature_overlays::mock::CANDIDATES[0].username;
        let selector: &'static str = Box::leak(format!("candidate-{first}").into_boxed_str());
        let row = cx.debug_bounds(selector).expect("first person drawn");
        let at = row.center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.run_until_parked();
        let dialog = cx.debug_bounds("dialog").expect("the dialog");
        for step in [-15.0, -15.0, -15.0, 15.0, 15.0, 15.0] {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.0), gpui::px(step))),
                touch_phase: gpui::TouchPhase::Moved,
                ..Default::default()
            });
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("dialog"), Some(dialog), "after {step}");
        }
        assert_eq!(cx.debug_bounds(selector), Some(row), "scrolled back");
    }
}
