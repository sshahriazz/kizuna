//! The Inbox and OS notifications, live (S10), headless: the sidebar's Inbox opens the inbox
//! screen, which shows the skeleton until its first page comes, then its filter chips and its
//! rows (who did what where, and when) with a clean tree matching its snapshot; Enter opens a
//! row's channel and marks it read, M marks the focused row unread; a filter asks for its own
//! page. An alert from a channel not open posts an OS notification with Mark as read and
//! Reply, and Mark as read marks it read and takes it away; one from the open channel posts
//! nothing. A connection update redraws neither the inbox nor the header's bell.

#![allow(clippy::unwrap_used)]

mod inbox_world;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use inbox_world::{
    alert, alerted, answer, answer_inbox, asked_inbox, in_front, open_inbox, place, posted_alert,
};
use kizuna_client_core::backend::{NotificationKind, NotificationTarget, ReadStateCommand};
use kizuna_desktop::shell::Place;
use kizuna_feature_inbox::names::SCREEN_VIEW;
use kizuna_session::{Command, Event, RenderCounts};
use kizuna_ui_kit::a11y::{Node, Snapshot};
use support::world::{connected, id, shell_window};
use support::{activate, baseline, find, poke, snapshot};

fn focused_node(tree: &Snapshot) -> Option<&Node> {
    tree.root
        .walk()
        .into_iter()
        .map(|(_, n)| n)
        .find(|n| n.focused)
}

/// Tabs until the focused node's name `matches` (at most 40 stops).
fn tab_to(cx: &mut VisualTestContext, matches: impl Fn(&str) -> bool) {
    for _ in 0..40 {
        let tree = snapshot(cx);
        if focused_node(&tree)
            .and_then(|n| n.label.as_deref())
            .is_some_and(&matches)
        {
            return;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    panic!("Tab never reached it:\n{}", snapshot(cx).root.outline());
}

#[gpui::test]
fn the_inbox_loads_then_shows_its_filters_and_rows(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_inbox(&view, cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Heading", |l| l == "Inbox").is_some(),
        "the header names the place:\n{}",
        tree.root.outline()
    );

    answer_inbox(&server, &session, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    for (role, name) in [
        ("Group", "Show"),
        ("Button", "Mark all read"),
        ("Button", "Notification settings"),
        ("ListItem", "Aiko mentioned you in #general"),
        ("ListItem", "Mateo replied in #general"),
        ("ListItem", "Lars reacted"),
    ] {
        assert!(
            find(&tree, role, |l| l.starts_with(name)).is_some(),
            "{role} {name:?} is missing:\n{outline}"
        );
    }
    assert!(
        find(&tree, "ListItem", |l| l.starts_with("Aiko")
            && l.ends_with("unread"))
        .is_some(),
        "an unread row says so:\n{outline}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    baseline::check("inbox", &outline);
}

#[gpui::test]
fn enter_opens_a_row_where_it_happened_and_m_marks_it_unread(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_inbox(&view, cx);
    answer_inbox(&server, &session, cx);

    // M on the read reaction marks it unread.
    tab_to(cx, |l| l.starts_with("Aiko"));
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    cx.simulate_keystrokes("m");
    cx.run_until_parked();
    let unread = server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationsRead {
                target: NotificationTarget::Ids(ids),
                read: false,
            }) if *ids == [id("n3")]
        )
    });
    assert!(unread.is_some(), "M marked the reaction unread");

    // Enter on the mention opens #general and marks it read.
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    activate(cx, "enter");
    let read = server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationsRead {
                target: NotificationTarget::Ids(ids),
                read: true,
            }) if *ids == [id("n1")]
        )
    });
    assert!(read.is_some(), "Enter marked the mention read");
    assert_eq!(place(&view, cx), Some(Place::Channel(id("general"))));
}

#[gpui::test]
fn a_filter_asks_for_its_own_first_page(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    open_inbox(&view, cx);
    answer_inbox(&server, &session, cx);
    assert!(asked_inbox(&server, Some(NotificationKind::Mention)).is_none());

    tab_to(cx, |l| l.starts_with("All"));
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    activate(cx, "space");
    assert!(
        asked_inbox(&server, Some(NotificationKind::Mention)).is_some(),
        "Mentions asked for its page"
    );
    // Until it comes, every kind's rows go (the reply isn't a mention).
    let tree = snapshot(cx);
    assert!(
        find(&tree, "ListItem", |l| l.starts_with("Mateo")).is_none(),
        "the other filter's rows went:\n{}",
        tree.root.outline()
    );
}

#[gpui::test]
fn an_alert_posts_an_os_notification_that_marks_read(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    in_front(&server, &session, cx);

    // From the open channel (#general, this window active): nothing.
    alerted(alert("general", "n8"), &server, &session, cx);
    assert!(cx.shown_system_notifications().is_empty());

    // From #design, nobody at the keys just now: posted, with its buttons; sent again by a
    // connection taken up again, not posted again.
    alerted(alert("design", "n9"), &server, &session, cx);
    alerted(alert("design", "n9"), &server, &session, cx);
    let shown = cx.shown_system_notifications();
    let [posted] = &shown[..] else {
        panic!("one notification, got {shown:?}")
    };
    assert_eq!(posted.title.as_ref(), "Aiko in #design");
    assert_eq!(posted.body.as_ref(), "Can you look at the tokens?");
    let actions: Vec<&str> = posted.actions.iter().map(|a| a.label.as_ref()).collect();
    assert_eq!(actions, ["Mark as read", "Reply"]);

    answer(&posted.tag, Some("read"), cx);
    let read = server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationsRead {
                target: NotificationTarget::Ids(ids),
                read: true,
            }) if *ids == [id("n9")]
        )
    });
    assert!(read.is_some(), "Mark as read marked it read");
    assert_eq!(
        cx.dismissed_system_notifications(),
        std::slice::from_ref(&posted.tag)
    );
}

#[gpui::test]
fn signing_out_takes_the_notifications_away_and_ignores_their_answers(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    let tag = posted_alert(&server, &session, cx);
    session.update(cx, |s, cx| s.sign_out(cx));
    cx.run_until_parked();
    assert!(
        cx.dismissed_system_notifications().contains(&tag),
        "signing out took it away"
    );
    answer(&tag, Some("read"), cx);
    let read = server.sent(|c| {
        matches!(
            c,
            Command::ReadState(ReadStateCommand::SetNotificationsRead { .. })
        )
    });
    assert!(read.is_none(), "another account's notice marks nothing");
}

#[gpui::test]
fn a_click_on_a_summary_opens_the_inbox(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let _ = posted_alert(&server, &session, cx);
    answer(&"kizuna-summary-1".into(), None, cx);
    assert_eq!(place(&view, cx), Some(Place::Inbox));
}

#[gpui::test]
fn a_connection_update_redraws_neither_the_inbox_nor_the_bell(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_inbox(&view, cx);
    answer_inbox(&server, &session, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.snapshot();
    assert!(drawn.contains_key(SCREEN_VIEW), "{drawn:?}");

    let before = counts.snapshot();
    server.say(Event::Status(connected(42)));
    poke(&session, cx);
    let redrawn = support::regions(counts.since(&before));
    assert_eq!(redrawn, ["status-bar"]);
}
