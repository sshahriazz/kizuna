//! A thread's root fetched on its own (batch 2; G13), headless: a thread known only from looking
//! it up for a notification (not in the inbox, its channel not loaded) opens with its root,
//! asked for around its id, once, with its reply count; a fetch that failed shows Try again in
//! the root's place, and the root comes once the connection is back.

#![allow(clippy::unwrap_used)]

mod support;
mod threads_world;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::{
    ApiError, Body, ErrorCode, FollowedThreads, HistoryAnchor, InboxCounts, Notification,
    NotificationKind, NotificationsPage, ReadStateCommand, ReadStateReply, ThreadSummary,
};
use kizuna_desktop::shell::{Place, Shell};
use kizuna_session::{
    ChatMessage, Command, CommandId, ConversationCommand, ConversationReply, Event, History,
    MessageKind, MessagingCommand, MessagingReply, Reply, ServerInfo, Session,
};
use support::world::{id, shell, shell_window};
use support::{NOW_MS, TestServer, activate, poke, snapshot};
use threads_world::{MINUTE, people};

/// The thread the right panel shows, if any.
fn shown(
    shell: &gpui::Entity<Shell>,
    cx: &mut VisualTestContext,
) -> Option<kizuna_session::ChannelId> {
    shell.read_with(cx, |s, cx| {
        s.thread_panel().map(|p| p.read(cx).thread().thread)
    })
}

/// The root's fetches sent so far: around its id, one message.
fn root_fetches(server: &TestServer) -> Vec<(CommandId, Command)> {
    server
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
        .collect()
}

/// "plan" opened from an Inbox mention, found only by looking it up (its channel not loaded,
/// not in the threads inbox), its replies in; the root's one fetch.
fn open_from_a_notification(
    cx: &mut TestAppContext,
) -> (
    TestServer,
    gpui::Entity<Session>,
    CommandId,
    &mut VisualTestContext,
) {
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

    let asked = root_fetches(&server);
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
        (id("general"), HistoryAnchor::AroundId(id("root-plan")))
    );
    // The replies come first: the divider heads them, with no root yet.
    threads_world::answer_replies(&server, &session, cx);
    assert!(cx.debug_bounds("replies-divider").is_some());
    assert!(cx.debug_bounds("thread-root").is_none(), "not here yet");
    (server, session, *fetch, cx)
}

/// The root's page: the root, its thread's summary.
fn root_page() -> History {
    let root = id("root-plan");
    let mut first = ChatMessage::new(
        id("general"),
        root,
        4,
        threads_world::mei(),
        MessageKind::Text(Body::plain("Shall we move the launch to Friday?")),
        NOW_MS - 120 * MINUTE,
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
    History {
        messages: vec![first],
        more_before: true,
        more_after: true,
        last_seq: 9,
        quoted: Vec::new(),
        threads: vec![summary],
        ..History::default()
    }
}

/// The root shows, leading the replies, with its count.
fn root_shows(cx: &mut VisualTestContext) {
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
    assert!(cx.debug_bounds("thread-root-failed").is_none());
}

#[gpui::test]
fn a_thread_found_only_for_a_notification_fetches_its_root(cx: &mut TestAppContext) {
    let (server, session, fetch, cx) = open_from_a_notification(cx);
    server.say(Event::Reply(
        fetch,
        Ok(Reply::Messaging(MessagingReply::History(root_page()))),
    ));
    poke(&session, cx);
    root_shows(cx);
}

#[gpui::test]
fn a_root_that_failed_shows_try_again_and_comes_once_reconnected(cx: &mut TestAppContext) {
    let (server, session, fetch, cx) = open_from_a_notification(cx);
    let down = || Err(ApiError::new(ErrorCode::Unspecified, "down").into());
    server.say(Event::Reply(fetch, down()));
    poke(&session, cx);
    assert!(
        cx.debug_bounds("thread-root-failed").is_some(),
        "Try again in the root's place"
    );
    let tree = snapshot(cx);
    assert!(
        support::find(&tree, "Button", |l| l == "Try again").is_some(),
        "{}",
        tree.root.outline()
    );
    assert_eq!(root_fetches(&server).len(), 1, "not asked again by itself");

    // Try again (Tab to it, Enter): asked anew; it fails again.
    for _ in 0..40 {
        let on = snapshot(cx)
            .root
            .walk()
            .into_iter()
            .find(|(_, n)| n.focused)
            .and_then(|(_, n)| n.label.clone());
        if on.as_deref() == Some("Try again") {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    activate(cx, "enter");
    poke(&session, cx);
    let asked = root_fetches(&server);
    assert_eq!(asked.len(), 2, "Try again asks for it anew");
    server.say(Event::Reply(asked[1].0, down()));
    poke(&session, cx);
    assert!(cx.debug_bounds("thread-root-failed").is_some());

    // The connection comes back: asked for again, and it comes.
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: std::time::Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(kizuna_session::PersonId::parse(support::arrival::ADA).unwrap()),
        start: kizuna_client_core::backend::SessionStart::New,
        presence_kept: false,
    }));
    poke(&session, cx);
    let asked = root_fetches(&server);
    assert_eq!(asked.len(), 3, "wanted anew once reconnected");
    server.say(Event::Reply(
        asked[2].0,
        Ok(Reply::Messaging(MessagingReply::History(root_page()))),
    ));
    poke(&session, cx);
    root_shows(cx);
}
