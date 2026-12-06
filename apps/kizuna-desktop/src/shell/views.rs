//! What the shell does with its views' events (slice 1.10, "Threads & DMs"):
//! a thread opens in the right panel, the DM list opens conversations,
//! "New message" opens the people picker in a dialog, a forum post opens as
//! a thread.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Role, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_feature_conversations::{DmListEvent, ForumEvent, NewDm};
use kizuna_feature_messaging::{Chrome, Conversation, MessagePane, MessagePaneEvent, ThreadsEvent};
use kizuna_feature_messaging::{PanelKind, SidePanel, SidePanelEvent};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape};
use kizuna_ui_kit::tokens::layout;

use super::{COMPOSER, MESSAGES, Route, Row, ShellView};

/// What the right panel shows.
pub enum Panel {
    /// The channel's details.
    Details,
    /// A thread, or a forum post.
    Thread(Entity<MessagePane>),
    /// The channel's members.
    Members(Entity<kizuna_feature_people::MemberList>),
    /// Someone's full profile.
    Profile(Entity<kizuna_feature_people::FullProfile>),
    /// The conversation's pinned messages or files.
    Side(Entity<SidePanel>),
    /// In a real workspace, a panel whose slice hasn't landed yet.
    Soon(super::server_panel::Soon),
}

impl ShellView {
    /// The right panel's thread, when one is open.
    #[must_use]
    pub fn thread(&self) -> Option<&Entity<MessagePane>> {
        match &self.panel {
            Panel::Thread(t) => Some(t),
            _ => None,
        }
    }

    /// What the right panel shows.
    #[must_use]
    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    /// Shows `panel` in the right panel (opening it), keeping `events`
    /// (its subscriptions) while it shows.
    pub(super) fn set_panel(
        &mut self,
        panel: Panel,
        events: Vec<gpui::Subscription>,
        cx: &mut Context<Self>,
    ) {
        self.panel = panel;
        self.panel_events = events;
        self.change(cx, |s| s.right_open = true);
        cx.notify();
    }

    /// Back to channel details, and the panel closed; focus to the messages.
    pub(super) fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = Panel::Details;
        self.panel_events.clear();
        self.change(cx, |s| s.right_open = false);
        self.enter_after_render(MESSAGES, window, cx);
    }

    /// The "New message" picker, while its dialog is open.
    #[must_use]
    pub fn new_dm(&self) -> Option<Entity<NewDm>> {
        self.new_dm_view.clone()
    }

    /// Whether the main pane shows a forum channel.
    pub(super) fn is_forum(&self) -> bool {
        matches!(self.route, Route::Channel(id)
            if mock::channel_by_id(id).kind == mock::ChannelKind::Forum)
    }

    pub(super) fn pane_event(
        &mut self,
        event: &MessagePaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.clone() {
            MessagePaneEvent::ToggleDetails => {
                if !matches!(self.panel, Panel::Details) {
                    self.panel = Panel::Details;
                    self.panel_events.clear();
                    if !self.sizes.right_open {
                        self.toggle_right_panel(window, cx);
                    }
                    cx.notify();
                } else {
                    self.toggle_right_panel(window, cx);
                }
            }
            MessagePaneEvent::ShowChannels => self.toggle_sidebar(window, cx),
            MessagePaneEvent::ShowMembers => self.show_members(window, cx),
            MessagePaneEvent::ShowPins => self.show_side(PanelKind::Pins, window, cx),
            MessagePaneEvent::ShowProfile(person, at) => {
                self.show_profile_card(person, at, kizuna_ui_kit::overlay::Side::Below, window, cx);
            }
            MessagePaneEvent::OpenThread(parent, root) => {
                let pane = cx.new(|cx| MessagePane::thread(parent, &root, window, cx));
                self.open_thread(pane, window, cx);
            }
            MessagePaneEvent::PickEmoji(what, at) => {
                let pane = self.pane.downgrade();
                self.open_emoji(pane, what, at, window, cx);
            }
            // Only a thread's pane sends these.
            MessagePaneEvent::Replied(..) | MessagePaneEvent::Close => {}
        }
    }

    /// The right panel's thread sent `event`.
    fn thread_event(
        &mut self,
        event: &MessagePaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.clone() {
            MessagePaneEvent::Replied(parent, root) => {
                self.pane
                    .update(cx, |p, cx| p.note_reply(parent.conversation(), root, cx));
                self.threads
                    .update(cx, |t, cx| t.note_reply(parent, root, cx));
            }
            MessagePaneEvent::Close => self.close_panel(window, cx),
            MessagePaneEvent::PickEmoji(what, at) => {
                if let Some(thread) = self.thread() {
                    let pane = thread.downgrade();
                    self.open_emoji(pane, what, at, window, cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn threads_event(
        &mut self,
        event: &ThreadsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ThreadsEvent::Open(parent, root) = event.clone();
        let pane = cx.new(|cx| MessagePane::thread(parent, &root, window, cx));
        self.open_thread(pane, window, cx);
    }

    pub(super) fn dm_list_event(
        &mut self,
        event: DmListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            DmListEvent::Open(id) => {
                self.open(Route::Dm(id), cx);
                self.enter_after_render(COMPOSER, window, cx);
            }
            DmListEvent::NewMessage => self.new_message(window, cx),
        }
    }

    pub(super) fn forum_event(
        &mut self,
        event: ForumEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ForumEvent::Open(id) = event;
        let pane = cx.new(|cx| MessagePane::post(id, window, cx));
        self.open_thread(pane, window, cx);
    }

    /// Shows `pane` (a thread) in the right panel; focus goes to its
    /// composer.
    fn open_thread(
        &mut self,
        pane: Entity<MessagePane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let events = vec![
            cx.observe(&pane, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &pane,
                window,
                |view, _, e: &MessagePaneEvent, window, cx| {
                    view.thread_event(e, window, cx);
                },
            ),
        ];
        let composer = pane.read(cx).composer().read(cx).focus_handle().clone();
        self.set_panel(Panel::Thread(pane), events, cx);
        self.focus_after_render = Some(composer);
    }

    /// The conversation's pinned messages or files in the right panel;
    /// focus goes into the list.
    pub fn show_side(&mut self, kind: PanelKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_server_workspace(cx) {
            let soon = match kind {
                PanelKind::Pins => super::server_panel::Soon::Pins,
                PanelKind::Files => super::server_panel::Soon::Files,
            };
            self.show_soon(soon, window, cx);
            return;
        }
        let pane = self.pane.clone();
        let side = cx.new(|cx| SidePanel::new(pane, kind, cx));
        let events = vec![cx.subscribe_in(
            &side,
            window,
            |view, _, e: &SidePanelEvent, window, cx| match e {
                SidePanelEvent::Jumped(_) => {
                    let list = view.pane.read(cx).list().focus_handle(cx);
                    view.focus_after_render = Some(list);
                    cx.notify();
                }
                SidePanelEvent::Close => view.close_panel(window, cx),
            },
        )];
        let focus = side.read(cx).focus_handle(cx);
        self.set_panel(Panel::Side(side), events, cx);
        self.focus_after_render = Some(focus);
    }

    /// Channel details' links: Members, Pinned messages, Files.
    pub(super) fn details_links(
        &self,
        theme: &kizuna_ui_kit::Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        use kizuna_ui_kit::button::button;
        let [members, pins, files] = &self.details_links;
        div()
            .pt(px(kizuna_ui_kit::tokens::space::S2))
            .flex()
            .flex_wrap()
            .gap(px(kizuna_ui_kit::tokens::space::S2))
            .child(
                button(
                    "details-members-link",
                    "Members",
                    ButtonStyle::Secondary,
                    members,
                    theme,
                )
                .compact()
                .on_click(cx.listener(|v, _, w, cx| v.show_members(w, cx))),
            )
            .child(
                button(
                    "details-pins-link",
                    "Pinned messages",
                    ButtonStyle::Secondary,
                    pins,
                    theme,
                )
                .compact()
                .on_click(cx.listener(|v, _, w, cx| v.show_side(PanelKind::Pins, w, cx))),
            )
            .child(
                button(
                    "details-files-link",
                    "Files",
                    ButtonStyle::Secondary,
                    files,
                    theme,
                )
                .compact()
                .on_click(cx.listener(|v, _, w, cx| v.show_side(PanelKind::Files, w, cx))),
            )
    }

    /// Shows `route` (from a shortcut) and moves focus into it.
    pub(super) fn go(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        self.open(route, cx);
        self.enter_after_render(MESSAGES, window, cx);
    }

    /// ⌘N: the people picker, in a dialog.
    pub fn new_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.new(|cx| NewDm::new(window, cx));
        let content = picker.clone();
        let dialog = self.new_dm.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.new_dm,
            move |window, cx| {
                let d = Dialog::new("New message", Shape::Centre, cx)
                    .body("Add one person for a DM, or more for a group.")
                    .content(content.clone())
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary),
                        cx,
                    )
                    .action(
                        DialogAction::new("start", "Start conversation", ButtonStyle::Primary),
                        cx,
                    );
                let field = content.read(cx).focus_handle(cx);
                window.focus(&field, cx);
                d
            },
            window,
            cx,
        );
        let chosen = picker.clone();
        let acted = cx.subscribe_in(
            &dialog,
            window,
            move |view, _, e: &DialogEvent, window, cx| {
                let DialogEvent::Action(action) = e;
                if action == "start" {
                    let people = chosen.read(cx).selected().to_vec();
                    view.start_dm(&people, window, cx);
                }
            },
        );
        self.new_dm.keep(acted);
        self.new_dm_view = Some(picker);
    }

    /// Opens the conversation with exactly `people` (started if new); focus
    /// goes to its composer.
    pub fn start_dm(
        &mut self,
        people: &[&'static str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if people.is_empty() {
            return;
        }
        let dm = mock::find_dm(people).unwrap_or_else(|| mock::start_dm(people));
        self.rows
            .entry(Row::Dm(dm.id))
            .or_insert_with(|| cx.focus_handle());
        self.collapsed.remove(&Row::DmHeader);
        self.new_dm_view = None;
        self.open(Route::Dm(dm.id), cx);
        self.dm_list.update(cx, |v, cx| v.refresh(cx));
        self.enter_after_render(COMPOSER, window, cx);
    }

    /// The main pane's own screens (Threads, Direct messages): the view
    /// fills the Messages region. `None` for conversations.
    pub(super) fn route_view(&mut self) -> Option<AnyElement> {
        let view: AnyElement = match self.route {
            Route::Threads => {
                let inbox = self.threads.clone();
                div().size_full().child(inbox).into_any_element()
            }
            Route::DirectMessages => {
                let list = self.dm_list.clone();
                div().size_full().child(list).into_any_element()
            }
            Route::Inbox => {
                let inbox = self.inbox.clone();
                div().size_full().child(inbox).into_any_element()
            }
            _ => return None,
        };
        Some(view)
    }

    /// The right panel's thread: header, replies and composer.
    pub(super) fn thread_panel(
        &self,
        thread: &Entity<MessagePane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chrome = Chrome {
            compact: false,
            sidebar_open: false,
            details_open: true,
        };
        let (header, messages, composer) = thread.update(cx, |p, cx| {
            (
                p.header(chrome, cx),
                p.messages(cx),
                p.composer_area(window, cx),
            )
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("thread-messages")
                    .role(Role::Group)
                    .aria_label("Replies")
                    .flex_1()
                    .min_h_0()
                    .child(messages),
            )
            .child(div().flex_none().child(composer))
    }

    /// A forum channel's grid, under the channel header.
    pub(super) fn forum_view(&self) -> impl IntoElement + use<> {
        div()
            .size_full()
            .max_w(px(layout::READING_MAX * 1.5))
            .child(self.forum.clone())
    }

    /// The thread's or the post's conversation, for tests.
    #[must_use]
    pub fn thread_conversation(&self, cx: &gpui::App) -> Option<Conversation> {
        self.thread().map(|t| t.read(cx).conversation())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, size};
    use kizuna_feature_messaging::Parent;

    use super::super::MESSAGES;
    use super::*;

    pub(in crate::shell) fn open(
        cx: &mut TestAppContext,
    ) -> (Entity<ShellView>, &mut VisualTestContext) {
        // Panes snap open and shut: these tests check where they end up.
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(true);
        });
        let (view, cx) = cx.add_window_view(|window, cx| ShellView::new(None, window, cx));
        cx.simulate_resize(size(px(1440.0), px(900.0)));
        cx.update(|window, cx| {
            let root = view.read(cx).root_focus().clone();
            window.focus(&root, cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    pub(in crate::shell) fn focused(
        view: &Entity<ShellView>,
        cx: &mut VisualTestContext,
    ) -> String {
        cx.update(|window, cx| view.read(cx).focused_name(window, cx))
            .unwrap_or_else(|| "nothing".into())
    }

    pub(in crate::shell) fn key(
        view: &Entity<ShellView>,
        cx: &mut VisualTestContext,
        keys: &str,
    ) -> String {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        focused(view, cx)
    }

    /// Enter / Space click on key-up, so send both halves.
    pub(in crate::shell) fn press(
        view: &Entity<ShellView>,
        cx: &mut VisualTestContext,
        key: &'static str,
    ) -> String {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
        focused(view, cx)
    }

    pub(in crate::shell) fn tab_to(
        view: &Entity<ShellView>,
        cx: &mut VisualTestContext,
        name: &str,
    ) {
        for _ in 0..60 {
            if focused(view, cx) == name {
                return;
            }
            key(view, cx, "tab");
        }
        panic!("never reached {name}; at {}", focused(view, cx));
    }

    #[gpui::test]
    fn a_thread_opens_beside_the_channel_takes_replies_and_closes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let pane = view.read_with(cx, |v, _| v.pane().clone());
        let root = pane.read_with(cx, |p, _| {
            p.log()
                .messages
                .iter()
                .find(|m| m.author == "priya" && m.thread.is_some())
                .map(|m| (m.id, m.thread.as_ref().unwrap().replies))
                .expect("Priya's thread")
        });
        cx.update(|window, cx| pane.update(cx, |p, cx| p.go_to(root.0, window, cx)));
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "messages");

        // T opens it in the right panel, focus in its composer.
        assert_eq!(key(&view, cx, "t"), "thread-composer");
        assert!(view.read_with(cx, |v, _| v.sizes().right_open));
        let conversation = view.read_with(cx, |v, cx| v.thread_conversation(cx));
        assert_eq!(
            conversation,
            Some(Conversation::Thread(Parent::Channel("design"), root.0))
        );
        assert!(cx.debug_bounds("replies-divider").is_some());

        // A reply counts in the channel's summary too.
        cx.simulate_input("On it");
        key(&view, cx, "enter");
        let thread = view.read_with(cx, |v, _| v.thread().cloned()).unwrap();
        assert_eq!(
            thread.read_with(cx, |t, _| t.log().replies()),
            root.1 as usize + 1
        );
        let replies = pane.read_with(cx, |p, _| {
            p.log()
                .message(root.0)
                .and_then(|m| m.thread.as_ref())
                .map(|t| t.replies)
        });
        assert_eq!(replies, Some(root.1 + 1));

        // Its close button: the panel goes, focus back in the messages.
        tab_to(&view, cx, "button:Close thread");
        assert_eq!(press(&view, cx, "enter"), "messages");
        assert!(view.read_with(cx, |v, _| v.thread().is_none() && !v.sizes().right_open));
    }

    #[gpui::test]
    fn the_threads_inbox_opens_a_thread(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        key(&view, cx, "secondary-shift-a");
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::Threads);
        assert!(
            focused(&view, cx).starts_with("thread:"),
            "on the first card"
        );
        assert_eq!(press(&view, cx, "enter"), "thread-composer");
        assert!(view.read_with(cx, |v, cx| v.thread_conversation(cx).is_some()));
    }

    #[gpui::test]
    fn the_dm_list_opens_conversations(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        assert_eq!(
            key(&view, cx, "secondary-shift-k"),
            "field:Find a conversation"
        );
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::DirectMessages);
        cx.simulate_input("elena");
        assert_eq!(key(&view, cx, "enter"), "composer");
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::Dm("dm-launch"));
    }

    #[gpui::test]
    fn new_message_starts_a_group_dm(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        assert_eq!(key(&view, cx, "secondary-n"), "field:To");
        let picker = view.read_with(cx, |v, _| v.new_dm()).expect("the picker");
        cx.simulate_input("mei");
        key(&view, cx, "enter");
        cx.simulate_input("lukas");
        key(&view, cx, "enter");
        assert_eq!(picker.read_with(cx, |p, _| p.selected().len()), 2);
        tab_to(&view, cx, "button:Start conversation");
        assert_eq!(press(&view, cx, "enter"), "composer");
        let Route::Dm(id) = view.read_with(cx, |v, _| v.route()) else {
            panic!("not a DM");
        };
        let dm = mock::dm_by_id(id);
        assert_eq!(dm.with.len(), 2);
        assert!(dm.with.contains(&"mei"));
        assert!(view.read_with(cx, |v, _| v.new_dm().is_none()));

        // The same people again: the same conversation.
        key(&view, cx, "secondary-n");
        view.update_in(cx, |v, window, cx| {
            v.start_dm(&["lukas", "mei"], window, cx)
        });
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::Dm(id));
    }

    #[gpui::test]
    fn the_forum_opens_a_post_as_a_thread(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update(cx, |v, cx| {
            v.open(Route::Channel(kizuna_feature_messaging::model::FORUM), cx)
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("conversations.forum:populated").is_some());
        view.update_in(cx, |v, window, cx| {
            v.regions.focus(MESSAGES, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(focused(&view, cx), "post:How to post an idea");
        key(&view, cx, "right");
        assert_eq!(press(&view, cx, "enter"), "thread-composer");
        let conversation = view.read_with(cx, |v, cx| v.thread_conversation(cx));
        assert!(matches!(
            conversation,
            Some(Conversation::Thread(Parent::Post("post-search-speed"), _))
        ));
    }
}
