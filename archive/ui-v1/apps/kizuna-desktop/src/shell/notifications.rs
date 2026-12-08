//! What the shell does with the Notifications screens (slice 1.10):
//!
//! - **Inbox** (⌘⇧I, or Inbox in the sidebar): the main pane's list of
//!   mentions, replies and reactions. Enter opens what it points at (the
//!   message in its channel, the DM, or the thread in the right panel); the
//!   sidebar's badge follows its unread count.
//! - **OS notification**: until the desktop sends real ones, the Inbox's
//!   "Preview a notification" draws one at the window's top-right, with
//!   focus on Reply. Reply opens it, "Mark as read" marks the Inbox item,
//!   Esc or × closes it; focus goes back where it was.
//! - **DND schedule**: your menu → Do not disturb → Schedule…, in a dialog
//!   (Cancel / Save).

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, Styled,
    Subscription, Window, deferred, div, px,
};
use kizuna_feature_notifications::{
    DndSchedule, Inbox, InboxEvent, InboxTarget, Notice, NotificationEvent, OsNotification,
    save_schedule,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, next_z, priority};
use kizuna_ui_kit::tokens::{layout, space};

use super::{MESSAGES, Route, ShellView};

/// The notification preview drawn over the window.
pub(super) struct NoticeOverlay {
    view: Entity<OsNotification>,
    z: usize,
    back: Option<FocusHandle>,
    _events: Subscription,
}

impl ShellView {
    pub(super) fn inbox_event(
        &mut self,
        event: InboxEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InboxEvent::Open(target) => self.open_target(target, window, cx),
            InboxEvent::PreviewNotification => {
                self.show_notice(kizuna_feature_notifications::sample(), window, cx);
            }
            InboxEvent::Unread(count) => {
                self.inbox_unread = count;
                cx.notify();
            }
        }
    }

    /// Shows what an Inbox item or a notification points at, focus in it.
    pub(super) fn open_target(
        &mut self,
        target: InboxTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            InboxTarget::Channel { channel, message } => {
                self.go(Route::Channel(channel), window, cx);
                if let Some(id) = message {
                    self.pane.update(cx, |p, cx| p.go_to(id, window, cx));
                }
            }
            InboxTarget::Dm(id) => self.go(Route::Dm(id), window, cx),
            InboxTarget::Thread { channel, root } => {
                self.go(Route::Channel(channel), window, cx);
                self.pane.update(cx, |p, cx| p.open_thread(root, cx));
            }
        }
    }

    /// Draws `notice` at the window's top-right, focus on Reply.
    pub fn show_notice(&mut self, notice: Notice, window: &mut Window, cx: &mut Context<Self>) {
        let back = window.focused(cx);
        let view = cx.new(|cx| OsNotification::new(notice, cx));
        let events = cx.subscribe_in(
            &view,
            window,
            |shell, view, event: &NotificationEvent, window, cx| {
                let target = view.read(cx).notice().target;
                match *event {
                    NotificationEvent::Open(target) => {
                        shell.notice = None;
                        shell.inbox.update(cx, |i, cx| i.mark_read(target, cx));
                        shell.open_target(target, window, cx);
                    }
                    NotificationEvent::MarkRead => {
                        shell.inbox.update(cx, |i, cx| i.mark_read(target, cx));
                        shell.close_notice(window, cx);
                    }
                    NotificationEvent::Dismiss => shell.close_notice(window, cx),
                }
                cx.notify();
            },
        );
        let reply = view.read(cx).focus_handle(cx);
        window.focus(&reply, cx);
        self.notice = Some(NoticeOverlay {
            view,
            z: next_z(cx),
            back,
            _events: events,
        });
        cx.notify();
    }

    /// Closes the notification preview; focus goes back where it was.
    pub(super) fn close_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(notice) = self.notice.take()
            && let Some(back) = notice.back
        {
            window.focus(&back, cx);
        }
        cx.notify();
    }

    /// The notification preview, when it shows.
    #[must_use]
    pub fn notice(&self) -> Option<&Entity<OsNotification>> {
        self.notice.as_ref().map(|n| &n.view)
    }

    /// The preview at the window's top-right, over everything but dialogs.
    pub(super) fn render_notice(&self) -> Option<impl IntoElement + use<>> {
        let notice = self.notice.as_ref()?;
        Some(
            deferred(
                div()
                    .absolute()
                    .top(px(layout::HEADER + space::S2))
                    .right(px(space::S4))
                    .child(notice.view.clone()),
            )
            .with_priority(priority(Kind::Toast, notice.z)),
        )
    }

    /// Your menu → Do not disturb → Schedule…: the schedule, in a dialog.
    pub fn open_dnd_schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| DndSchedule::new(window, cx));
        let content = editor.clone();
        let dialog = self.dnd_dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dnd_dialog,
            move |window, cx| {
                let d = Dialog::new("Do not disturb schedule", Shape::Centre, cx)
                    .body("Pause notifications at the same times every week.")
                    .content(content.clone())
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary),
                        cx,
                    )
                    .action(DialogAction::new("save", "Save", ButtonStyle::Primary), cx);
                let first = content.read(cx).focus_handle(cx);
                window.focus(&first, cx);
                d
            },
            window,
            cx,
        );
        let draft = editor.clone();
        let acted = cx.subscribe_in(&dialog, window, move |_, _, e: &DialogEvent, _, cx| {
            let DialogEvent::Action(action) = e;
            if action == "save" {
                let schedule = draft.read(cx).schedule();
                save_schedule(schedule, cx);
            }
        });
        self.dnd_dialog.keep(acted);
        self.dnd_view = Some(editor);
    }

    /// The DND schedule editor, while its dialog is open.
    #[must_use]
    pub fn dnd_schedule(&self) -> Option<&Entity<DndSchedule>> {
        self.dnd_dialog
            .is_open()
            .then_some(self.dnd_view.as_ref())
            .flatten()
    }

    /// The Inbox.
    #[must_use]
    pub fn inbox(&self) -> &Entity<Inbox> {
        &self.inbox
    }

    /// Focus into the Inbox's list (after ⌘⇧I).
    pub(super) fn show_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Route::Inbox, window, cx);
        self.enter_after_render(MESSAGES, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use kizuna_feature_notifications::Schedule;

    use super::super::views::tests::{focused, key, open, press};
    use super::*;
    use kizuna_ui_kit::overlay::DialogEvent;

    /// ⌘⇧I, ↓, Enter: the message it points at, in its channel.
    #[gpui::test]
    fn the_inbox_opens_what_it_points_at(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.simulate_keystrokes("secondary-shift-i");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.route()), Route::Inbox);
        assert!(cx.debug_bounds("notifications.inbox:populated").is_some());
        let unread = view.read_with(cx, |v, _| v.inbox_unread);
        // The first item: Mei in #design; Enter marks it read and goes there.
        let target = view.read_with(cx, |v, cx| v.inbox.read(cx).items_shown()[0].target);
        let InboxTarget::Channel { channel, .. } = target else {
            panic!("the first item is a channel message: {target:?}");
        };
        cx.update(|window, cx| {
            let list = view.read(cx).inbox.read(cx).focus_handle(cx);
            window.focus(&list, cx);
        });
        assert_eq!(focused(&view, cx), "inbox:1");
        press(&view, cx, "enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.route()),
            Route::Channel(channel)
        );
        assert_eq!(view.read_with(cx, |v, _| v.inbox_unread), unread - 1);
    }

    /// Preview, Mark as read: the Inbox item is read; Esc on another closes
    /// it and focus goes back.
    #[gpui::test]
    fn the_notification_preview(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update_in(cx, |v, window, cx| v.show_inbox(window, cx));
        cx.run_until_parked();
        let before = focused(&view, cx);
        view.update_in(cx, |v, window, cx| {
            v.show_notice(kizuna_feature_notifications::sample(), window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("notifications.os:populated").is_some());
        let unread = view.read_with(cx, |v, _| v.inbox_unread);
        // Reply has focus; "Mark as read" is just before it.
        assert_eq!(focused(&view, cx), "button:Reply");
        cx.update(|window, cx| window.focus_prev(cx));
        assert_eq!(focused(&view, cx), "button:Mark as read");
        press(&view, cx, "enter");
        assert!(view.read_with(cx, |v, _| v.notice().is_none()));
        assert_eq!(view.read_with(cx, |v, _| v.inbox_unread), unread - 1);
        assert_eq!(focused(&view, cx), before);

        view.update_in(cx, |v, window, cx| {
            v.show_notice(kizuna_feature_notifications::sample(), window, cx);
        });
        cx.run_until_parked();
        key(&view, cx, "escape");
        assert!(view.read_with(cx, |v, _| v.notice().is_none()));
        assert_eq!(focused(&view, cx), before);
    }

    /// Your menu → Do not disturb → Schedule…: Save keeps the schedule.
    #[gpui::test]
    fn the_dnd_schedule_from_your_menu(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update_in(cx, |v, window, cx| {
            v.me_menu_pick("dnd:schedule", window, cx)
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("notifications.dnd-schedule:populated")
                .is_some()
        );
        let editor = view
            .read_with(cx, |v, _| v.dnd_schedule().cloned())
            .unwrap();
        // The switch has focus: Space turns the schedule off.
        press(&view, cx, "space");
        assert!(!editor.read_with(cx, |e, _| e.schedule().enabled));
        let dialog = view
            .read_with(cx, |v, _| v.dnd_dialog.view().cloned())
            .unwrap();
        dialog.update(cx, |_, cx| cx.emit(DialogEvent::Action("save".into())));
        cx.run_until_parked();
        let saved: Schedule = cx.update(|_, cx| kizuna_feature_notifications::saved_schedule(cx));
        assert!(!saved.enabled);
    }
}
