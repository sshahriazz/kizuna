//! Alerts and what opening one does (G50, G86, G155, G157), headless: a click opens the
//! conversation at the message, Reply with the keys in its composer; a thread nobody here
//! follows is looked up once, by its id, and opens over its channel; what can't be opened ends
//! in the Inbox with the reason in a toast, never in another channel: gone, left, offline, no
//! answer in time. The click that started the app opens once there is a window. While the
//! window is in use an alert is a toast in it, not the OS's, and takes no focus; one from
//! someone not known yet waits for the name, one request for all of them.

#![allow(clippy::unwrap_used)]

mod inbox_world;
mod support;
mod threads_world;

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use inbox_world::{
    alert, alerted, answer, answer_names, asked_names, in_front, place, posted_alert,
};
use kizuna_client_core::backend::{
    Alert, ApiError, BackendError, ErrorCode, HistoryAnchor, ReadStateCommand, Thread,
};
use kizuna_client_view::inbox::tag::Tag;
use kizuna_client_view::inbox::{Destination, words};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::{Place, composer_of};
use kizuna_session::{
    ChannelId, Command, CommandId, ConversationCommand, ConversationReply, Event, MessagingCommand,
    Reply, Session, Status,
};
use kizuna_ui_kit::a11y::Snapshot;
use support::world::{answer_channels, id, on_shell, region, shell, shell_window, workspace};
use support::{TestServer, activate, find, kit, poke, signed_in, snapshot, wait};

/// The lookups of threads by id sent so far.
fn lookups(server: &TestServer) -> Vec<CommandId> {
    server.all_sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::FetchThreads { .. })
        )
    })
}

/// The server answers the last lookup.
fn looked_up(
    answer: Result<Vec<Thread>, BackendError>,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let asked = *lookups(server).last().expect("the thread is looked up");
    let answer = answer.map(|found| Reply::Conversation(ConversationReply::Threads(found)));
    server.say(Event::Reply(asked, answer));
    poke(session, cx);
}

/// Thread "plan" of #general, its root "root-plan"; nobody here follows it.
fn plan() -> Thread {
    Thread {
        id: id("plan"),
        channel: id("general"),
        root: Some(id("root-plan")),
        workspace: Some(id("acme")),
        created_by: None,
        created_at_ms: 1,
        following: false,
    }
}

/// How often the page around message `name` of `channel` was asked for.
fn went_to(channel: &str, name: &str, server: &TestServer) -> usize {
    let (want, message): (ChannelId, _) = (id(channel), id(name));
    server
        .all_sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory {
                    channel,
                    anchor: HistoryAnchor::AroundId(m),
                    ..
                }) if *channel == want && *m == message
            )
        })
        .len()
}

/// The thread the open right panel shows, if any.
fn panel(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Option<ChannelId> {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, cx| {
        s.thread_panel().map(|p| p.read(cx).thread().thread)
    })
}

/// A toast says `sentence`.
fn said(sentence: &str, cx: &mut VisualTestContext) -> bool {
    let tree = snapshot(cx);
    find(&tree, "Status", |l| l.contains(sentence)).is_some()
}

fn focused(tree: &Snapshot) -> Option<String> {
    let nodes = tree.root.walk();
    let node = nodes.into_iter().map(|(_, n)| n).find(|n| n.focused)?;
    Some(node.label.clone().unwrap_or_default())
}

/// Tabs to the control named `name`.
fn tab_to(name: &str, cx: &mut VisualTestContext) {
    for _ in 0..60 {
        if focused(&snapshot(cx)).as_deref() == Some(name) {
            return;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    panic!("Tab never reached {name}:\n{}", snapshot(cx).root.outline());
}

#[gpui::test]
fn a_click_opens_the_channel_at_the_message(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let tag = posted_alert(&server, &session, cx);
    assert_eq!(went_to("design", "m9", &server), 0);
    answer(&tag, None, cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
    assert_eq!(went_to("design", "m9", &server), 1, "at its message, once");
    // #design is open and in front now: the next alert from it says nothing.
    let mut next = alert("design", "n10");
    next.message = Some(id("m10"));
    alerted(next, &server, &session, cx);
    assert_eq!(cx.shown_system_notifications().len(), 1);
}

#[gpui::test]
fn reply_opens_it_with_the_keys_in_the_composer(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let tag = posted_alert(&server, &session, cx);
    answer(&tag, Some("reply"), cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
    assert_eq!(went_to("design", "m9", &server), 1);
    let shell = shell(&view, cx);
    assert_eq!(region(&shell, cx), Some("composer"));
    let typing = shell.read_with(cx, |s, cx| s.composer().read(cx).focus_handle(cx));
    assert!(
        cx.update(|window, _| typing.is_focused(window)),
        "in its field"
    );
}

#[gpui::test]
fn a_thread_not_followed_is_looked_up_once_and_opens_over_its_channel(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Channel(id("design")), cx));
    alerted(alert("plan", "n9"), &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    let before = lookups(&server).len();
    answer(&posted.tag, Some("reply"), cx);
    assert_eq!(
        place(&view, cx),
        Some(Place::Channel(id("design"))),
        "nowhere until the server says where"
    );
    looked_up(Ok(vec![plan()]), &server, &session, cx);
    assert!(lookups(&server).len() <= before + 1, "asked for once");
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
    assert_eq!(panel(&view, cx), Some(id("plan")));
    assert_eq!(
        went_to("plan", "m9", &server),
        1,
        "the reply, in the thread"
    );
    assert!(went_to("general", "root-plan", &server) > 0, "its root");
    let typing = shell.read_with(cx, |s, cx| {
        let panel = s.thread_panel().unwrap().read(cx);
        let composer = composer_of(panel.composer(), cx).unwrap();
        composer.read(cx).focus_handle(cx)
    });
    assert!(
        cx.update(|window, _| typing.is_focused(window)),
        "the keys are in the thread's composer"
    );
}

/// Gone, never there and not allowed are one answer.
#[gpui::test]
fn what_is_gone_ends_in_the_inbox_and_says_so(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    alerted(alert("secret", "n9"), &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    answer(&posted.tag, None, cx);
    looked_up(Ok(Vec::new()), &server, &session, cx);
    assert_eq!(place(&view, cx), Some(Place::Inbox));
    assert!(said(words::OPEN_GONE, cx));
    assert_eq!(panel(&view, cx), None);
}

/// An older server refuses in words; it isn't asked again.
#[gpui::test]
fn an_older_server_is_asked_once_and_its_words_are_shown(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    alerted(alert("plan", "n9"), &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    answer(&posted.tag, None, cx);
    let asked = lookups(&server).len();
    let old = ApiError::new(
        ErrorCode::Unavailable,
        kizuna_client_core::backend::CANT_DO_YET,
    );
    looked_up(Err(BackendError::Api(old)), &server, &session, cx);
    wait(Duration::from_secs(30), cx);
    assert_eq!(lookups(&server).len(), asked, "not asked again");
    assert_eq!(place(&view, cx), Some(Place::Inbox));
    assert!(said("Couldn't open it.", cx));
}

#[gpui::test]
fn offline_says_so_and_a_known_channel_still_opens(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let known = posted_alert(&server, &session, cx);
    alerted(alert("plan", "n10"), &server, &session, cx);
    let unknown = cx.shown_system_notifications().pop().expect("posted");
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    answer(&unknown.tag, None, cx);
    // The thread may have been looked up as its alert came: still unanswered, so it can't be.
    assert_eq!(place(&view, cx), Some(Place::Inbox));
    assert!(said(words::OPEN_OFFLINE, cx));
    answer(&known, None, cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
}

#[gpui::test]
fn no_answer_in_time_says_so_once(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    alerted(alert("plan", "n9"), &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    answer(&posted.tag, None, cx);
    wait(Duration::from_secs(9), cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
    wait(Duration::from_secs(2), cx);
    assert_eq!(place(&view, cx), Some(Place::Inbox));
    assert!(said(words::OPEN_SLOW, cx));
    // The answer comes after all: the person isn't taken anywhere now.
    looked_up(Ok(vec![plan()]), &server, &session, cx);
    assert_eq!(place(&view, cx), Some(Place::Inbox));
}

#[gpui::test]
fn going_elsewhere_calls_it_off(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    alerted(alert("plan", "n9"), &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    answer(&posted.tag, None, cx);
    let shell = shell(&view, cx);
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |nav, cx| nav.open(Place::Channel(id("design")), cx));
    cx.run_until_parked();
    looked_up(Ok(vec![plan()]), &server, &session, cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
    assert_eq!(panel(&view, cx), None);
}

#[gpui::test]
fn another_workspaces_opens_there_once_its_channels_are_in(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    server.say(Event::Pushed(kizuna_session::Push::WorkspaceCreated(
        workspace("zen"),
    )));
    poke(&session, cx);
    let elsewhere = Alert {
        workspace: Some(id("zen")),
        ..alert("design", "n9")
    };
    alerted(elsewhere, &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    answer(&posted.tag, None, cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
    answer_channels(&server, &session, "zen", cx);
    let shell = shell(&view, cx);
    let open = shell.read_with(cx, |s, cx| s.nav().read(cx).workspace());
    assert_eq!(open, Some(id("zen")));
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
}

#[gpui::test]
fn a_workspace_left_says_so(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    let elsewhere = Alert {
        workspace: Some(id("gone")),
        ..alert("design", "n9")
    };
    alerted(elsewhere, &server, &session, cx);
    let posted = cx.shown_system_notifications().pop().expect("posted");
    answer(&posted.tag, None, cx);
    // The workspaces the test server pushed aren't the whole list until it answers for it.
    wait(Duration::from_secs(11), cx);
    assert_eq!(place(&view, cx), Some(Place::Inbox));
    let tree = snapshot(cx).root.outline();
    assert!(
        tree.contains(words::OPEN_NOT_IN_WORKSPACE) || tree.contains(words::OPEN_SLOW),
        "{tree}"
    );
}

/// The OS hands over the click that started the app before there is a window, or anyone
/// signed in to one; and another account's, clicked here, opens nothing and says so.
#[gpui::test]
fn the_click_that_started_the_app_opens_once_there_is_a_window(cx: &mut TestAppContext) {
    kit(cx);
    let (session, server) = signed_in(cx);
    // A run before this one posted it, for the same person.
    let tag = Tag {
        me: session.read_with(cx, |s, _| s.engine().me()),
        notification: Some(id("n9")),
        to: Destination {
            workspace: Some(id("acme")),
            conversation: id("design"),
            message: Some(id("m9")),
        },
        seq: 9,
    };
    cx.simulate_system_notification_response(gpui::SystemNotificationResponse {
        tag: tag.to_string().into(),
        action_id: None,
    });
    cx.run_until_parked();
    let (view, server, _session, cx) = on_shell(session, server, cx);
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
    assert_eq!(went_to("design", "m9", &server), 1);

    let theirs = Tag {
        me: Some(id("someone-else")),
        ..tag
    };
    answer(&theirs.to_string().into(), Some("read"), cx);
    answer(&theirs.to_string().into(), None, cx);
    assert!(said(words::OPEN_OTHER_ACCOUNT, cx));
    assert_eq!(went_to("design", "m9", &server), 1);
    let marked = server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationsRead { .. })
        )
    });
    assert!(marked.is_none(), "nor is it marked");
}

#[gpui::test]
fn while_the_window_is_in_use_an_alert_is_a_toast_and_takes_no_focus(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    in_front(&server, &session, cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    let before = focused(&snapshot(cx));
    alerted(alert("design", "n9"), &server, &session, cx);
    alerted(alert("design", "n9"), &server, &session, cx);
    assert!(
        cx.shown_system_notifications().is_empty(),
        "not the OS's too"
    );
    let shell = shell(&view, cx);
    let toaster = shell.read_with(cx, |s, _| s.toaster().clone());
    assert_eq!(toaster.read_with(cx, |t, _| t.showing()), 1, "once");
    let tree = snapshot(cx);
    assert_eq!(focused(&tree), before, "focus stays");
    assert!(
        find(&tree, "Status", |l| l.contains("Aiko in #design")
            && l.contains("Can you look at the tokens?"))
        .is_some(),
        "read out:\n{}",
        tree.root.outline()
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());

    // Its buttons, by keyboard: Mark as read marks it read and it goes.
    tab_to("Mark as read", cx);
    activate(cx, "enter");
    let read = server.all_sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationsRead { read: true, .. })
        )
    });
    assert_eq!(read.len(), 1);
    assert_eq!(toaster.read_with(cx, |t, _| t.showing()), 0);

    // Another: Reply opens it, the keys in the composer.
    let mut next = alert("design", "n10");
    next.message = Some(id("m10"));
    alerted(next, &server, &session, cx);
    tab_to("Reply", cx);
    activate(cx, "enter");
    assert_eq!(place(&view, cx), Some(Place::Channel(id("design"))));
    assert_eq!(region(&shell, cx), Some("composer"));

    // A minute away from the keys: the OS's again.
    wait(Duration::from_secs(61), cx);
    alerted(alert("general", "n11"), &server, &session, cx);
    assert_eq!(cx.shown_system_notifications().len(), 1);
}

#[gpui::test]
fn alerts_from_someone_new_wait_for_one_answer_and_say_who(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    let before = asked_names(&server).len();
    let new = |name: &str, n: &str| Alert {
        actor: Some(id("noor")),
        message: Some(id(name)),
        ..alert("design", n)
    };
    for i in 0..5 {
        alerted(
            new(&format!("w{i}"), &format!("w{i}")),
            &server,
            &session,
            cx,
        );
    }
    assert!(cx.shown_system_notifications().is_empty(), "held");
    assert_eq!(asked_names(&server).len(), before + 1, "one request");
    let asked = *asked_names(&server).last().unwrap();
    let noor = kizuna_session::Profile::new(id("noor"), "noor", "Noor");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Identity(kizuna_session::IdentityReply::Profiles(
            vec![noor],
        ))),
    ));
    poke(&session, cx);
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 5);
    assert!(shown.iter().all(|n| n.title.as_ref() == "Noor in #design"));
    answer_names(&server, &session, cx);
    wait(Duration::from_secs(10), cx);
    assert_eq!(cx.shown_system_notifications().len(), 5, "each shown once");
}

#[gpui::test]
fn a_name_that_never_comes_holds_an_alert_four_seconds(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);
    let unknown = Alert {
        actor: Some(id("noor")),
        ..alert("design", "n9")
    };
    alerted(unknown, &server, &session, cx);
    wait(Duration::from_secs(3), cx);
    assert!(cx.shown_system_notifications().is_empty());
    wait(Duration::from_secs(2), cx);
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0].title.as_ref(),
        "#design",
        "where, never \"Someone\""
    );
}

#[gpui::test]
fn the_inbox_opens_by_its_shortcut_with_focus_in_the_list_and_previews_one(
    cx: &mut TestAppContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    in_front(&server, &session, cx);
    cx.simulate_keystrokes("secondary-shift-i");
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Some(Place::Inbox));
    let first = focused(&snapshot(cx)).unwrap_or_default();
    assert!(first.starts_with("Aiko mentioned you"), "{first}");

    tab_to("Preview a notification", cx);
    activate(cx, "enter");
    assert!(said("Mei Chen in #design", cx));
    activate(cx, "enter");
    let shell = shell(&view, cx);
    let toaster = shell.read_with(cx, |s, _| s.toaster().clone());
    assert_eq!(
        toaster.read_with(cx, |t, _| t.showing()),
        1,
        "one at a time"
    );
    assert!(cx.shown_system_notifications().is_empty());
    assert!(lookups(&server).is_empty(), "it is about nobody real");
}
