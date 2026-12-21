//! Threads opened from elsewhere, and what an open thread leaves alone (S9), headless: an
//! Inbox row and an OS notification in a thread open it beside its channel; no OS notification
//! posts for the thread open beside it; closing the thread syncs its draft at once, and ⌘.
//! after it has gone opens it again (owner decision 16); a reply
//! arriving in the thread, or sent from it, redraws neither the main list nor the sidebar.

#![allow(clippy::unwrap_used)]

mod support;
mod threads_world;

use gpui::{SystemNotificationResponse, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    Alert, AlertKind, Body, InboxCounts, Notification, NotificationKind, NotificationsPage,
    ReadStateCommand, ReadStatePush, ReadStateReply,
};
use kizuna_desktop::shell::{Place, Shell};
use kizuna_feature_composer::ComposerView;
use kizuna_feature_messaging::names::{LIST_VIEW, REPLIES_LIST_VIEW, SCREEN_VIEW};
use kizuna_session::{
    ChatMessage, Command, Event, MessageKind, MessagingCommand, Push, RenderCounts, Reply,
};
use support::world::{id, shell, shell_window};
use support::{NOW_MS, activate, poke, snapshot};
use threads_world::{MINUTE, open_plan, people};

/// The thread the right panel shows, if any.
fn shown(
    shell: &gpui::Entity<Shell>,
    cx: &mut VisualTestContext,
) -> Option<kizuna_session::ChannelId> {
    shell.read_with(cx, |s, cx| {
        s.thread_panel().map(|p| p.read(cx).thread().thread)
    })
}

/// The open thread's composer, focused.
fn thread_composer(
    shell: &gpui::Entity<Shell>,
    cx: &mut VisualTestContext,
) -> gpui::Entity<ComposerView> {
    let panel = shell
        .read_with(cx, |s, _| s.thread_panel().cloned())
        .unwrap();
    let composer = panel
        .read_with(cx, |p, cx| {
            kizuna_desktop::shell::composer_of(p.composer(), cx)
        })
        .unwrap();
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    composer
}

/// Mei's mention in the thread "plan".
fn in_plan() -> Alert {
    Alert {
        kind: AlertKind::Mention,
        workspace: Some(id("acme")),
        channel: Some(id("plan")),
        message: Some(id("m9")),
        seq: 9,
        actor: Some(id("mei")),
        emoji: String::new(),
        text: "Friday?".into(),
        unreadable: false,
        notification: Some(id("n9")),
        created_at_ms: NOW_MS,
        summary: None,
        urgent: false,
    }
}

#[gpui::test]
fn an_inbox_row_in_a_thread_opens_the_thread_beside_its_channel(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    // The threads inbox makes "plan" known.
    threads_world::open_inbox(&server, &session, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Inbox, cx));
    cx.run_until_parked();
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::FetchNotifications(_))
            )
        })
        .expect("the inbox asked for its first page");
    let note = Notification {
        id: id("n1"),
        kind: NotificationKind::Mention,
        workspace: Some(id("acme")),
        channel: id("plan"),
        message: id("r2"),
        actor: id("mei"),
        emoji: String::new(),
        created_at_ms: NOW_MS - MINUTE,
        read: false,
        text: "Friday it is.".into(),
        unreadable: false,
    };
    let page = NotificationsPage {
        notifications: vec![note],
        more: false,
        unread: InboxCounts {
            all: 1,
            mentions: 1,
            replies: 0,
            reactions: 0,
        },
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::Notifications(page))),
    ));
    poke(&session, cx);
    for _ in 0..40 {
        let tree = snapshot(cx);
        let row = tree
            .root
            .walk()
            .into_iter()
            .find(|(_, n)| n.focused)
            .and_then(|(_, n)| n.label.clone());
        if row.is_some_and(|l| l.starts_with("Mei Chen")) {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    activate(cx, "enter");
    let place = shell.read_with(cx, |s, cx| s.nav().read(cx).place());
    assert_eq!(place, Some(Place::Channel(id("general"))));
    assert_eq!(shown(&shell, cx), Some(id("plan")), "the thread beside it");
}

#[gpui::test]
fn an_os_notification_in_a_thread_opens_it_and_none_posts_while_it_is_open(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.update(|_, cx| cx.set_app_identity("app.bitbound.kizuna", "Kizuna"));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    people(&server, &session, cx);
    threads_world::open_inbox(&server, &session, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Channel(id("general")), cx));
    cx.run_until_parked();
    server.say(Event::Pushed(Push::ReadState(ReadStatePush::Alert(
        Box::new(in_plan()),
    ))));
    poke(&session, cx);
    let shown_now = cx.shown_system_notifications();
    let [posted] = &shown_now[..] else {
        panic!("one notification, got {shown_now:?}")
    };
    cx.simulate_system_notification_response(SystemNotificationResponse {
        tag: posted.tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
    assert_eq!(shown(&shell, cx), Some(id("plan")), "it opened the thread");

    // Open beside #general, in the active window: the next one there posts nothing.
    let again = Alert {
        message: Some(id("m10")),
        seq: 10,
        notification: Some(id("n10")),
        ..in_plan()
    };
    server.say(Event::Pushed(Push::ReadState(ReadStatePush::Alert(
        Box::new(again),
    ))));
    poke(&session, cx);
    assert_eq!(cx.shown_system_notifications().len(), 1, "no new one");
}

#[gpui::test]
fn closing_the_thread_syncs_its_draft_at_once(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_plan(&server, &session, cx);
    let shell = shell(&view, cx);
    thread_composer(&shell, cx);
    cx.simulate_input("Half a tho");
    cx.run_until_parked();
    let saves = || {
        server.all_sent(|c| {
            matches!(c, Command::Messaging(MessagingCommand::UpdateDraft(d))
                if d.channel == id("plan"))
        })
    };
    assert!(saves().is_empty(), "waiting for a pause in typing");
    // Closed well within the pause: the draft goes now, not never.
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    cx.run_until_parked();
    assert!(shown(&shell, cx).is_none());
    assert_eq!(saves().len(), 1, "synced as the thread closed");
}

#[gpui::test]
fn after_a_full_close_the_shortcut_reopens_the_thread(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_plan(&server, &session, cx);
    let shell = shell(&view, cx);
    assert_eq!(shown(&shell, cx), Some(id("plan")));
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    cx.run_until_parked();
    assert!(shown(&shell, cx).is_none(), "closed, the thread goes");
    support::motion::quiet(cx);
    assert!(
        cx.debug_bounds(kizuna_desktop::shell::names::DETAILS)
            .is_none(),
        "the panel has gone"
    );
    // ⌘. again: the thread it showed, not the details (owner decision 16, as in v1).
    cx.dispatch_action(kizuna_ui_kit::shell::ToggleRightPanel);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.sizes().right_open));
    assert_eq!(shown(&shell, cx), Some(id("plan")), "the thread again");
}

#[gpui::test]
fn a_reply_in_the_thread_redraws_neither_the_main_list_nor_the_sidebar(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    open_plan(&server, &session, cx);
    let shell = shell(&view, cx);
    thread_composer(&shell, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let untouched = |redrawn: &std::collections::BTreeMap<&'static str, u64>| {
        for name in [SCREEN_VIEW, LIST_VIEW, "sidebar"] {
            assert!(!redrawn.contains_key(name), "{name}: {redrawn:?}");
        }
    };

    // Lars replies.
    let before = counts.snapshot();
    let reply = ChatMessage::new(
        id("plan"),
        id("r3"),
        3,
        id("lars"),
        MessageKind::Text(Body::plain("Booked the room.")),
        NOW_MS,
    );
    server.say(Event::Pushed(Push::MessagePosted(Box::new(reply), None)));
    poke(&session, cx);
    let redrawn = counts.since(&before);
    assert!(redrawn.contains_key(REPLIES_LIST_VIEW), "{redrawn:?}");
    untouched(&redrawn);

    // Ada replies from the thread.
    let before = counts.snapshot();
    cx.simulate_input("Thanks");
    activate(cx, "enter");
    assert!(
        server
            .sent(
                |c| matches!(c, Command::Messaging(MessagingCommand::SendMessage { channel, .. })
                if *channel == id("plan"))
            )
            .is_some(),
        "sent to the thread:\n{}",
        snapshot(cx).root.outline()
    );
    untouched(&counts.since(&before));
}

/// G13: a thread known only from looking it up for a notification (not in the inbox, its
/// channel not loaded) opens with its root: fetched on its own, once, with its reply count.
#[gpui::test]
fn a_thread_found_only_for_a_notification_fetches_its_root(cx: &mut TestAppContext) {
    use kizuna_client_core::backend::{FollowedThreads, HistoryAnchor, ThreadSummary};
    use kizuna_session::{ConversationCommand, ConversationReply, History, MessagingReply};

    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    people(&server, &session, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Inbox, cx));
    cx.run_until_parked();
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::FetchNotifications(_))
            )
        })
        .expect("the inbox asked for its first page");
    let note = Notification {
        id: id("n1"),
        kind: NotificationKind::Mention,
        workspace: Some(id("acme")),
        channel: id("plan"),
        message: id("r2"),
        actor: id("mei"),
        emoji: String::new(),
        created_at_ms: NOW_MS - MINUTE,
        read: false,
        text: "Friday it is.".into(),
        unreadable: false,
    };
    let page = NotificationsPage {
        notifications: vec![note],
        more: false,
        unread: InboxCounts {
            all: 1,
            mentions: 1,
            replies: 0,
            reactions: 0,
        },
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::Notifications(page))),
    ));
    poke(&session, cx);
    // "plan" is no channel of acme's and not in the threads inbox: it is looked up.
    let lookup = server
        .sent(|c| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchFollowedThreads(_))
            )
        })
        .expect("the thread is looked up");
    let mut found = threads_world::row("plan", "Shall we move the launch to Friday?", 2, 3, true);
    found.root = None;
    server.say(Event::Reply(
        lookup,
        Ok(Reply::Conversation(ConversationReply::FollowedThreads(
            FollowedThreads {
                threads: vec![found],
                more: false,
                unread_count: 1,
            },
        ))),
    ));
    poke(&session, cx);
    for _ in 0..40 {
        let tree = snapshot(cx);
        let row = tree
            .root
            .walk()
            .into_iter()
            .find(|(_, n)| n.focused)
            .and_then(|(_, n)| n.label.clone());
        if row.is_some_and(|l| l.starts_with("Mei Chen")) {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    activate(cx, "enter");
    assert_eq!(shown(&shell, cx), Some(id("plan")), "it opened the thread");
    poke(&session, cx);

    let root = id("root-plan");
    let asked: Vec<_> = server
        .all_sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory {
                    anchor: HistoryAnchor::AroundId(_),
                    limit: 1,
                    ..
                })
            )
        })
        .into_iter()
        .filter_map(|asked| server.command(asked).map(|c| (asked, c)))
        .collect();
    let [
        (
            fetch,
            Command::Messaging(MessagingCommand::FetchHistory {
                channel, anchor, ..
            }),
        ),
    ] = &asked[..]
    else {
        panic!("the root, asked for once: {asked:?}")
    };
    assert_eq!(
        (*channel, anchor.clone()),
        (id("general"), HistoryAnchor::AroundId(root))
    );
    // The replies come first: the divider heads them, with no root yet.
    threads_world::answer_replies(&server, &session, cx);
    assert!(cx.debug_bounds("replies-divider").is_some());
    assert!(cx.debug_bounds("thread-root").is_none(), "not here yet");
    let mut first = ChatMessage::new(
        id("general"),
        root,
        4,
        threads_world::mei(),
        MessageKind::Text(Body::plain("Shall we move the launch to Friday?")),
        NOW_MS - 120 * threads_world::MINUTE,
    );
    first.thread = Some(id("plan"));
    let summary = ThreadSummary {
        thread: id("plan"),
        channel: id("general"),
        root,
        reply_count: 2,
        last_reply_at_ms: NOW_MS,
        recent_authors: vec![threads_world::mei()],
        last_message_seq: 2,
    };
    let page = History {
        messages: vec![first],
        more_before: true,
        more_after: true,
        last_seq: 9,
        quoted: Vec::new(),
        threads: vec![summary],
    };
    server.say(Event::Reply(
        *fetch,
        Ok(Reply::Messaging(MessagingReply::History(page))),
    ));
    poke(&session, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        outline.contains("Shall we move the launch to Friday?"),
        "the root shows:\n{outline}"
    );
    assert!(
        outline.contains("general · 2 replies"),
        "with its count:\n{outline}"
    );
    let over = cx
        .debug_bounds("thread-root")
        .expect("the root, in the list");
    let divider = cx.debug_bounds("replies-divider").expect("the divider");
    assert!(over.bottom() <= divider.top(), "leading the replies");
}
