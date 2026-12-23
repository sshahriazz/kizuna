//! The inbox and alerts, as the server says them: notifications of #general in "acme", their
//! first page, who they are from, and an alert.

#![allow(dead_code)] // each test uses some of it

use gpui::{Entity, SharedString, SystemNotificationResponse, VisualTestContext};
use kizuna_client_core::backend::{
    Alert, AlertKind, InboxCounts, Notification, NotificationKind, NotificationsPage,
    NotificationsQuery, ReadStateCommand, ReadStatePush, ReadStateReply,
};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_session::{
    Command, CommandId, Event, IdentityCommand, IdentityReply, Profile, Push, Reply, Session,
};

use crate::support::world::{id, shell};
use crate::support::{NOW_MS, TestServer, poke};

pub const MINUTE: i64 = 60_000;

/// A notification of #general in "acme", `ago` minutes old.
pub fn note(name: &str, kind: NotificationKind, actor: &str, text: &str, ago: i64) -> Notification {
    Notification {
        id: id(name),
        kind,
        workspace: Some(id("acme")),
        channel: id("general"),
        message: id(name),
        actor: id(actor),
        emoji: if kind == NotificationKind::Reaction {
            "🎉".into()
        } else {
            String::new()
        },
        created_at_ms: NOW_MS - ago * MINUTE,
        read: false,
        text: text.into(),
        unreadable: false,
    }
}

/// The inbox's first page: a mention and a reply (unread), a reaction (read).
pub fn page() -> NotificationsPage {
    let reaction = note(
        "n3",
        NotificationKind::Reaction,
        "lars",
        "The new tokens are in.",
        180,
    );
    let mention = "Can you look at the tokens?";
    NotificationsPage {
        notifications: vec![
            note("n1", NotificationKind::Mention, "aiko", mention, 4),
            note("n2", NotificationKind::Reply, "mateo", "Done, merged.", 60),
            Notification {
                read: true,
                ..reaction
            },
        ],
        more: false,
        unread: InboxCounts {
            all: 2,
            mentions: 1,
            replies: 1,
            reactions: 0,
        },
    }
}

pub fn profiles() -> Vec<Profile> {
    vec![
        Profile::new(id("aiko"), "aiko", "Aiko"),
        Profile::new(id("mateo"), "mateo", "Mateo"),
        Profile::new(id("lars"), "lars", "Lars"),
    ]
}

/// The last first-page request for `kind`'s notifications.
pub fn asked_inbox(server: &TestServer, kind: Option<NotificationKind>) -> Option<CommandId> {
    server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::FetchNotifications(NotificationsQuery {
                kind: k,
                before: None,
                ..
            })) if *k == kind
        )
    })
}

/// The server answers the inbox's first page (every kind) and who is in it.
pub fn answer_inbox(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asked = asked_inbox(server, None).expect("the inbox asked for its first page");
    server.say(Event::Reply(
        asked,
        Ok(Reply::ReadState(ReadStateReply::Notifications(page()))),
    ));
    poke(session, cx);
    answer_names(server, session, cx);
}

/// The server answers the last request for names, if there was one.
pub fn answer_names(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    if let Some(asked) = asked_names(server).last() {
        server.say(Event::Reply(
            *asked,
            Ok(Reply::Identity(IdentityReply::Profiles(profiles()))),
        ));
        poke(session, cx);
    }
}

/// Every request for names so far.
pub fn asked_names(server: &TestServer) -> Vec<CommandId> {
    server.all_sent(|c| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. })))
}

/// Opens the Inbox from the shell.
pub fn open_inbox(view: &Entity<AppView>, cx: &mut VisualTestContext) {
    let shell = shell(view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Inbox, cx));
    cx.run_until_parked();
}

/// Where the main pane is.
pub fn place(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<Place> {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, cx| s.nav().read(cx).place())
}

/// An alert from `channel` in "acme", by Aiko: message "m9".
pub fn alert(channel: &str, notification: &str) -> Alert {
    Alert {
        kind: AlertKind::Mention,
        workspace: Some(id("acme")),
        channel: Some(id(channel)),
        message: Some(id("m9")),
        seq: 9,
        actor: Some(id("aiko")),
        emoji: String::new(),
        text: "Can you look at the tokens?".into(),
        unreadable: false,
        notification: Some(id(notification)),
        created_at_ms: NOW_MS,
        summary: None,
        urgent: false,
    }
}

/// The server sends `alert`.
pub fn alerted(
    alert: Alert,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    server.say(Event::Pushed(Push::ReadState(ReadStatePush::Alert(
        Box::new(alert),
    ))));
    poke(session, cx);
}

/// The window in front, OS notifications kept, the inbox's first page in.
pub fn in_front(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    // The app sets its identity at startup (`kizuna_desktop::init`); the test platform keeps
    // notifications only then.
    cx.update(|_, cx| cx.set_app_identity("app.bitbound.kizuna", "Kizuna"));
    // In front, as the app is while someone reads #general (the test platform's windows
    // start inactive).
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    answer_inbox(server, session, cx);
}

/// One alert from #design posted: its tag.
pub fn posted_alert(
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) -> SharedString {
    in_front(server, session, cx);
    alerted(alert("design", "n9"), server, session, cx);
    let shown = cx.shown_system_notifications();
    let [posted] = &shown[..] else {
        panic!("one notification, got {shown:?}")
    };
    posted.tag.clone()
}

/// The person presses notification `tag`, or its button `action`.
pub fn answer(tag: &SharedString, action: Option<&str>, cx: &mut VisualTestContext) {
    cx.simulate_system_notification_response(SystemNotificationResponse {
        tag: tag.clone(),
        action_id: action.map(|a| a.to_owned().into()),
    });
    cx.run_until_parked();
}
