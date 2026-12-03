//! The Inbox, the OS notification and the DND schedule, by keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, Focusable, KeyUpEvent, Keystroke, Render,
    TestAppContext, VisualTestContext, Window,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::focus;

use super::*;

fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| focus::focused_name(window, cx))
        .map_or_else(|| "nothing".into(), |n| n.to_string())
}

fn key(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Enter / Space click on key-up, so send both halves.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

/// Tab (the shell's root moves focus; these views stand alone).
fn tab(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    cx.run_until_parked();
}

/// Shift-Tab.
fn back(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_prev(cx));
    cx.run_until_parked();
}

fn open<V: Render + Focusable>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (Entity<V>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        kizuna_ui_kit::shortcuts::register(cx, shortcuts());
        kizuna_ui_kit::shortcuts::apply(cx);
    });
    let (view, cx) = cx.add_window_view(build);
    cx.update(|window, cx| {
        let h = view.read(cx).focus_handle(cx);
        window.focus(&h, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

fn events<V: EventEmitter<E>, E: Clone + 'static>(
    view: &Entity<V>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<E>>>, gpui::Subscription) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let sub =
        cx.update(|_, cx| cx.subscribe(view, move |_, e: &E, _| log.borrow_mut().push(e.clone())));
    (seen, sub)
}

#[test]
fn the_inventory_is_complete_and_the_mock_is_sound() {
    let ids: Vec<_> = SCREENS.iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        [
            "notifications.inbox",
            "notifications.os",
            "notifications.dnd-schedule"
        ]
    );
    assert!(SCREENS.iter().all(|s| s.area == "Notifications"));
    let unread = mock::ITEMS.iter().filter(|i| i.unread).count();
    assert_eq!(unread as u32, core::INBOX_UNREAD);
    for item in mock::ITEMS {
        assert_ne!(item.from, core::ME, "nobody notifies you of yourself");
        let _ = core::person_by_id(item.from);
        let _ = item.target.place();
        match item.target {
            InboxTarget::Channel {
                message: Some(m), ..
            } => assert!((1..300).contains(&m)),
            InboxTarget::Thread { root, .. } => assert!((1..300).contains(&root)),
            InboxTarget::Channel { message: None, .. } | InboxTarget::Dm(_) => {}
        }
    }
    let mut seen: Vec<_> = mock::ITEMS.iter().map(|i| i.id).collect();
    seen.dedup();
    assert_eq!(seen.len(), mock::ITEMS.len());
    assert_eq!(
        InboxTarget::Thread {
            channel: "dev-ops",
            root: 188
        }
        .place(),
        "Thread in #dev-ops"
    );
    assert_eq!(
        InboxTarget::Dm("dm-launch").place(),
        "Mateo, Lukas and Elena"
    );
}

#[gpui::test]
fn the_inbox_filters_by_tab_and_opens_by_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Inbox::new);
    let (seen, _sub) = events::<_, InboxEvent>(&view, cx);
    assert!(cx.debug_bounds("notifications.inbox:populated").is_some());
    assert_eq!(view.read_with(cx, |v, _| v.unread()), core::INBOX_UNREAD);
    assert_eq!(view.read_with(cx, |v, _| v.items_shown().len()), 20);
    assert_eq!(focused(cx), "inbox:1", "the list, at the newest");

    // ↓ ↓ Enter: Lukas's reaction in #general opens, and is read now.
    key(cx, "down");
    key(cx, "down");
    assert_eq!(focused(cx), "inbox:3");
    press(cx, "enter");
    assert_eq!(
        seen.borrow().last(),
        Some(&InboxEvent::Open(InboxTarget::Channel {
            channel: "general",
            message: Some(256)
        }))
    );
    assert_eq!(view.read_with(cx, |v, _| v.unread()), 3);
    assert!(seen.borrow().contains(&InboxEvent::Unread(3)));

    // M: unread again; M: read.
    key(cx, "m");
    assert_eq!(view.read_with(cx, |v, _| v.unread()), 4);
    key(cx, "m");
    assert_eq!(view.read_with(cx, |v, _| v.unread()), 3);
    assert_eq!(focused(cx), "inbox:3", "M is not type-ahead");

    // End, Home.
    key(cx, "end");
    assert_eq!(focused(cx), "inbox:20");
    key(cx, "home");
    assert_eq!(focused(cx), "inbox:1");

    // Shift-Tab: the tabs. → Mentions: only mentions, from the first.
    back(cx);
    assert_eq!(focused(cx), "tab:All");
    key(cx, "right");
    assert_eq!(view.read_with(cx, |v, _| v.tab()), InboxTab::Mentions);
    let kinds = view.read_with(cx, |v, _| {
        v.items_shown().iter().map(|i| i.kind).collect::<Vec<_>>()
    });
    assert_eq!(kinds.len(), 7);
    assert!(kinds.iter().all(|k| *k == InboxKind::Mention));
    key(cx, "right");
    assert_eq!(view.read_with(cx, |v, _| v.tab()), InboxTab::Replies);
    assert_eq!(view.read_with(cx, |v, _| v.unread_in(InboxTab::Replies)), 1);

    // Tab into the replies; Enter opens Priya's thread reply.
    tab(cx);
    assert_eq!(focused(cx), "inbox:2");
    press(cx, "enter");
    assert_eq!(
        seen.borrow().last(),
        Some(&InboxEvent::Open(InboxTarget::Thread {
            channel: "dev-ops",
            root: 188
        }))
    );
    assert_eq!(view.read_with(cx, |v, _| v.unread_in(InboxTab::Replies)), 0);

    // Reactions, by End on the tabs.
    back(cx);
    key(cx, "end");
    assert_eq!(view.read_with(cx, |v, _| v.tab()), InboxTab::Reactions);
    assert!(view.read_with(cx, |v, _| {
        v.items_shown()
            .iter()
            .all(|i| matches!(i.kind, InboxKind::Reaction(_)))
    }));

    // "Mark all read", then focus moves on to the list.
    back(cx);
    assert_eq!(focused(cx), "button:Mark all read");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |v, _| v.unread()), 0);
    assert_eq!(seen.borrow().last(), Some(&InboxEvent::Unread(0)));
    assert_eq!(focused(cx), "inbox:3");

    // "Preview a notification".
    back(cx);
    back(cx);
    assert_eq!(focused(cx), "button:Preview a notification");
    press(cx, "enter");
    assert_eq!(seen.borrow().last(), Some(&InboxEvent::PreviewNotification));
}

#[gpui::test]
fn an_empty_tab_says_so_and_the_tabs_keep_focus(cx: &mut TestAppContext) {
    let only_mentions: Vec<InboxItem> = mock::ITEMS
        .iter()
        .copied()
        .filter(|i| i.kind == InboxKind::Mention)
        .collect();
    let (view, cx) = open(cx, move |w, cx| Inbox::with_items(only_mentions, w, cx));
    back(cx);
    assert_eq!(focused(cx), "tab:All");
    key(cx, "end");
    assert_eq!(view.read_with(cx, |v, _| v.tab()), InboxTab::Reactions);
    assert!(cx.debug_bounds("notifications.inbox:empty").is_some());
    assert_eq!(focused(cx), "tab:Reactions");
    // With nothing listed, the view's focus is the tabs.
    let h = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&h, cx));
    assert_eq!(focused(cx), "tab:Reactions");
    key(cx, "left");
    assert!(cx.debug_bounds("notifications.inbox:empty").is_some());
    key(cx, "home");
    assert!(cx.debug_bounds("notifications.inbox:populated").is_some());

    // The mock's mark_read by target, as the OS notification asks.
    let target = InboxTarget::Dm("dm-launch");
    cx.update(|_, cx| view.update(cx, |v, cx| v.mark_read(target, cx)));
    assert_eq!(view.read_with(cx, |v, _| v.unread()), 1);
}

#[gpui::test]
fn the_os_notification_replies_marks_read_and_closes(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, |_, cx| OsNotification::new(sample(), cx));
    let (seen, _sub) = events::<_, NotificationEvent>(&view, cx);
    assert!(cx.debug_bounds("notifications.os:populated").is_some());
    assert_eq!(focused(cx), "button:Reply");
    press(cx, "enter");
    assert_eq!(
        *seen.borrow(),
        [NotificationEvent::Open(InboxTarget::Channel {
            channel: "design",
            message: Some(214)
        })]
    );
    back(cx);
    assert_eq!(focused(cx), "button:Mark as read");
    press(cx, "space");
    back(cx);
    assert_eq!(focused(cx), "button:Close notification");
    press(cx, "enter");
    key(cx, "escape");
    assert_eq!(
        seen.borrow()[1..],
        [
            NotificationEvent::MarkRead,
            NotificationEvent::Dismiss,
            NotificationEvent::Dismiss
        ]
    );

    // A notice from an Inbox item.
    let reaction = Notice::from(&mock::ITEMS[2]);
    assert_eq!(reaction.title.as_ref(), "Lukas Becker in #general");
    assert!(reaction.body.starts_with("Reacted 🎉 to “The new shell"));
    assert_eq!(Notice::from(&mock::ITEMS[3]).title.as_ref(), "Mateo Silva");
}

#[test]
fn schedules_summarise_themselves() {
    let mut s = Schedule::default();
    assert_eq!(s.summary(), "Weekdays, 18:00 to 09:00");
    s.days = [false, false, false, false, false, true, true];
    assert_eq!(s.summary(), "Weekends, 18:00 to 09:00");
    s.days = [true; 7];
    s.from = s.to;
    assert_eq!(s.summary(), "Every day, all day");
    s.days = [true, false, true, false, true, false, false];
    s.from = 22 * 60 + 30;
    assert_eq!(s.summary(), "Mon, Wed, Fri, 22:30 to 09:00");
    s.enabled = false;
    assert_eq!(s.summary(), "Off");
    assert_eq!(clock(0), "00:00");
}

#[gpui::test]
fn the_dnd_schedule_is_set_by_keyboard(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, DndSchedule::new);
    let summary = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.summary());
    assert!(
        cx.debug_bounds("notifications.dnd-schedule:populated")
            .is_some()
    );
    assert_eq!(focused(cx), "switch:Pause notifications on a schedule");
    assert_eq!(summary(cx), "Weekdays, 18:00 to 09:00");

    // From: Enter opens the times; typing 2 1 jumps to 21:00.
    tab(cx);
    assert_eq!(focused(cx), "button:From: 18:00");
    press(cx, "enter");
    assert!(view.read_with(cx, |v, _| v.menu_open()));
    key(cx, "2");
    key(cx, "1");
    press(cx, "enter");
    assert!(!view.read_with(cx, |v, _| v.menu_open()));
    assert_eq!(view.read_with(cx, |v, _| v.schedule().from), 21 * 60);
    assert_eq!(
        focused(cx),
        "button:From: 21:00",
        "focus back on the select"
    );

    // To: End is 23:30.
    tab(cx);
    assert_eq!(focused(cx), "button:To: 09:00");
    press(cx, "enter");
    key(cx, "end");
    press(cx, "enter");
    assert_eq!(summary(cx), "Weekdays, 21:00 to 23:30");

    // The days: Saturday on, Monday off.
    for _ in 0..6 {
        tab(cx);
    }
    assert_eq!(focused(cx), "toggle:Saturday");
    press(cx, "space");
    for _ in 0..5 {
        back(cx);
    }
    assert_eq!(focused(cx), "toggle:Monday");
    press(cx, "enter");
    assert_eq!(
        view.read_with(cx, |v, _| v.schedule().days),
        [false, true, true, true, true, true, false]
    );
    assert_eq!(summary(cx), "Tue, Wed, Thu, Fri, Sat, 21:00 to 23:30");

    // Urgent mentions.
    for _ in 0..7 {
        tab(cx);
    }
    assert_eq!(focused(cx), "checkbox:Let urgent mentions through");
    press(cx, "space");
    assert!(view.read_with(cx, |v, _| v.schedule().urgent));

    // Off: the rest leaves the Tab order.
    let switch = view.read_with(cx, |v, cx| v.focus_handle(cx));
    cx.update(|window, cx| window.focus(&switch, cx));
    press(cx, "space");
    assert_eq!(summary(cx), "Off");
    tab(cx);
    assert_eq!(
        focused(cx),
        "switch:Pause notifications on a schedule",
        "nothing else to reach"
    );
    press(cx, "space");
    assert!(view.read_with(cx, |v, _| v.schedule().enabled));
    tab(cx);
    assert_eq!(focused(cx), "button:From: 21:00");

    // Saved, the next editor starts from it.
    let s = view.read_with(cx, |v, _| v.schedule());
    cx.update(|_, cx| save_schedule(s, cx));
    let again = cx.update(|window, cx| cx.new(|cx| DndSchedule::new(window, cx)));
    assert_eq!(again.read_with(cx, |v, _| v.schedule()), s);
}
