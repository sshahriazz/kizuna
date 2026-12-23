//! The Inbox past its first pages (G63) and the tray's dip (G155), headless: a page is asked for
//! as the list nears its end, one request each, and after a failure only by Try again; what is
//! on screen stays where it is as pages and new notifications come, with none missing or twice;
//! a list of thousands draws a screenful. The tray dips for a mention while the window is in
//! front, and not for a reaction, a muted channel's reply, do not disturb or a page loading.

#![allow(clippy::unwrap_used)]

mod inbox_world;
mod support;

use std::collections::HashSet;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use inbox_world::{answer_names, asked_inbox, note, open_inbox};
use kizuna_client_core::backend::{
    ApiError, BackendError, ErrorCode, InboxCounts, Notification, NotificationId, NotificationKind,
    NotificationPref, NotificationPrefs, NotificationsPage, NotificationsQuery, PrefScope,
    ReadStateCommand, ReadStatePush, ReadStateReply,
};
use kizuna_client_view::inbox::words;
use kizuna_feature_inbox::names::ROW_VIEW;
use kizuna_session::{Command, CommandId, Event, Push, RenderCounts, Reply, Session};
use kizuna_ui_kit::a11y::Snapshot;
use support::world::{id, shell, shell_window};
use support::{TestServer, activate, find, poke, snapshot, wait};

const PAGE: usize = 50;

/// Notifications `from..to` of the inbox, newest first ("n0", "n1", …), all read mentions.
fn some(from: usize, to: usize) -> Vec<Notification> {
    (from..to)
        .map(|i| {
            let ago = i64::try_from(i).unwrap() + 1;
            let words = format!("Number {i}");
            let mut n = note(
                &format!("n{i}"),
                NotificationKind::Mention,
                "aiko",
                &words,
                ago,
            );
            n.read = true;
            n
        })
        .collect()
}

fn page(from: usize, to: usize, more: bool) -> Reply {
    Reply::ReadState(ReadStateReply::Notifications(NotificationsPage {
        notifications: some(from, to),
        more,
        unread: InboxCounts::default(),
    }))
}

/// The requests for a later page so far, with where each starts.
fn later_pages(server: &TestServer) -> Vec<(CommandId, NotificationId)> {
    server
        .all_sent(|c| {
            matches!(
                c,
                Command::ReadState(ReadStateCommand::FetchNotifications(NotificationsQuery {
                    before: Some(_),
                    ..
                }))
            )
        })
        .into_iter()
        .filter_map(|asked| match server.command(asked) {
            Some(Command::ReadState(ReadStateCommand::FetchNotifications(q))) => {
                Some((asked, q.before?))
            }
            _ => None,
        })
        .collect()
}

/// The notifications held.
fn held(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<NotificationId> {
    session.read_with(cx, |s, _| {
        let rows = s.engine().notifications().rows();
        rows.iter().map(|n| n.id).collect()
    })
}

fn focused(tree: &Snapshot) -> String {
    let nodes = tree.root.walk();
    let node = nodes.into_iter().map(|(_, n)| n).find(|n| n.focused);
    node.and_then(|n| n.label.clone()).unwrap_or_default()
}

/// The Inbox open with its first page of `first`, focus in the list.
fn opened(
    first: usize,
    cx: &mut TestAppContext,
) -> (
    Entity<kizuna_desktop::app_view::AppView>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1200.0), gpui::px(800.0)));
    let asked = asked_inbox(&server, None).expect("the first page");
    server.say(Event::Reply(asked, Ok(page(0, first, true))));
    poke(&session, cx);
    answer_names(&server, &session, cx);
    cx.simulate_keystrokes("secondary-shift-i");
    cx.run_until_parked();
    (view, server, session, cx)
}

#[gpui::test]
fn each_page_is_asked_for_once_as_the_end_nears(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = opened(PAGE, cx);
    assert!(later_pages(&server).is_empty(), "the top needs no more");
    for to in [2, 3, 4, 5, 6] {
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        cx.simulate_keystrokes("up");
        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        let asked = later_pages(&server);
        assert_eq!(asked.len(), to - 1, "one request for page {to}");
        let (request, before) = *asked.last().unwrap();
        let from = (to - 1) * PAGE;
        assert_eq!(before, id(&format!("n{}", from - 1)), "after the last held");
        // One comes while the page is on its way: on top, and nothing shifts or repeats.
        let new = note(
            &format!("new{to}"),
            NotificationKind::Reply,
            "aiko",
            "Hello",
            0,
        );
        server.say(Event::Pushed(Push::ReadState(
            ReadStatePush::NotificationCreated(Box::new(new)),
        )));
        poke(&session, cx);
        server.say(Event::Reply(request, Ok(page(from - 1, to * PAGE, to < 6))));
        poke(&session, cx);
        let rows = held(&session, cx);
        assert_eq!(rows.len(), to * PAGE + to - 1);
        assert_eq!(rows.iter().collect::<HashSet<_>>().len(), rows.len());
        assert!(
            focused(&snapshot(cx)).contains(&format!("Number {}", from - 1)),
            "focus stays on its row: {}",
            focused(&snapshot(cx))
        );
    }
    // Past the two hundred the inbox used to stop at, to the last.
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    assert!(focused(&snapshot(cx)).contains("Number 299"));
    wait(Duration::from_secs(5), cx);
    assert_eq!(later_pages(&server).len(), 5, "and no more");
}

#[gpui::test]
fn a_page_that_fails_waits_for_try_again(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = opened(PAGE, cx);
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let (request, _) = later_pages(&server)[0];
    let error = ApiError::new(ErrorCode::NotFound, "Not now.");
    server.say(Event::Reply(request, Err(BackendError::Api(error))));
    poke(&session, cx);
    for _ in 0..5 {
        cx.simulate_keystrokes("home");
        cx.simulate_keystrokes("end");
        wait(Duration::from_secs(2), cx);
    }
    assert_eq!(later_pages(&server).len(), 1, "never again by itself");
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(outline.contains(words::LOAD_MORE_FAILED), "{outline}");
    assert_eq!(held(&session, cx).len(), PAGE, "the rows stay");
    for _ in 0..40 {
        if focused(&snapshot(cx)) == "Try again" {
            break;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    activate(cx, "enter");
    assert_eq!(later_pages(&server).len(), 2);
}

/// A page with nothing in it that still says there is more: never a loop.
#[gpui::test]
fn an_empty_page_ends_it(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = opened(PAGE, cx);
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    let (request, _) = later_pages(&server)[0];
    server.say(Event::Reply(request, Ok(page(0, 0, true))));
    poke(&session, cx);
    wait(Duration::from_secs(5), cx);
    assert_eq!(later_pages(&server).len(), 1);
}

#[gpui::test]
fn five_thousand_draw_a_screenful(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = opened(4_990, cx);
    let counts = cx.update(|_, cx| RenderCounts::install(cx));
    let before = counts.snapshot();
    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = counts.since(&before)[ROW_VIEW];
    assert!(drawn < 400, "a few screenfuls, not the list: {drawn}");
    let (request, _) = later_pages(&server)[0];
    server.say(Event::Reply(request, Ok(page(4_990, 5_040, true))));
    poke(&session, cx);
    assert_eq!(held(&session, cx).len(), 5_000, "as many as are kept");
    wait(Duration::from_secs(5), cx);
    assert_eq!(later_pages(&server).len(), 1, "no more asked for");
    let tree = snapshot(cx);
    assert!(focused(&tree).contains("Number 4989"));
    assert!(tree.root.outline().contains(&words::full()));
}

/// The Inbox shortcut's plays so far.
fn dips(view: &Entity<kizuna_desktop::app_view::AppView>, cx: &mut VisualTestContext) -> u32 {
    let shell = shell(view, cx);
    shell.read_with(cx, |s, cx| s.tray(cx).read(cx).player().plays())
}

fn arrives(
    name: &str,
    kind: NotificationKind,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let new = note(name, kind, "aiko", "Hello", 0);
    server.say(Event::Pushed(Push::ReadState(
        ReadStatePush::NotificationCreated(Box::new(new)),
    )));
    poke(session, cx);
    // Past `icon-quiet`.
    wait(Duration::from_secs(30), cx);
}

#[gpui::test]
fn the_tray_dips_for_what_is_said_to_you(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    let asked = asked_inbox(&server, None).expect("the first page");
    server.say(Event::Reply(asked, Ok(page(0, 5, false))));
    poke(&session, cx);
    arrives("x1", NotificationKind::Mention, &server, &session, cx);
    assert_eq!(dips(&view, cx), 0, "nobody is looking");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert_eq!(dips(&view, cx), 0, "nor for what came before, or a page");
    arrives("x2", NotificationKind::Mention, &server, &session, cx);
    assert_eq!(dips(&view, cx), 1);
    arrives("x3", NotificationKind::Reaction, &server, &session, cx);
    assert_eq!(dips(&view, cx), 1, "a reaction isn't said to you");
    let muted = NotificationPrefs {
        mutes: vec![NotificationPref {
            scope: PrefScope::Channel(id("general")),
            muted: true,
            muted_until_ms: 0,
        }],
        ..NotificationPrefs::default()
    };
    server.say(Event::Pushed(Push::ReadState(ReadStatePush::Prefs(muted))));
    poke(&session, cx);
    arrives("x4", NotificationKind::Reply, &server, &session, cx);
    assert_eq!(dips(&view, cx), 1, "muted");
    arrives("x5", NotificationKind::Mention, &server, &session, cx);
    assert_eq!(dips(&view, cx), 2, "muted, but it mentions you");
    // The tray moves by itself: the sidebar draws only for the count.
    open_inbox(&view, cx);
    let tree = snapshot(cx);
    assert!(find(&tree, "TreeItem", |l| l.starts_with("Inbox")).is_some());
}

/// Every control of the toolbar is wholly in the window, however narrow: the actions go under
/// the chips.
#[gpui::test]
fn nothing_in_the_toolbar_is_cut_off(cx: &mut TestAppContext) {
    let (_view, _server, _session, cx) = opened(PAGE, cx);
    for (width, height) in [(1600., 900.), (1200., 800.), (760., 600.), (360., 480.)] {
        let window = gpui::size(gpui::px(width), gpui::px(height));
        cx.simulate_resize(window);
        cx.run_until_parked();
        for control in [
            "inbox-filter-0",
            "inbox-filter-3",
            "inbox-preview",
            "inbox-mark-all",
            "inbox-settings",
        ] {
            let bounds = cx.debug_bounds(control).expect(control);
            assert!(
                bounds.right() <= window.width && bounds.size.width >= gpui::px(24.),
                "{control} at {width}: {bounds:?}"
            );
        }
    }
}
