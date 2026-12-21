//! O5: the app opens on the last state. One run sees its workspace and channels and keeps them
//! in the person's local database (in memory here, as the app's would be on disk); the next run
//! starts with the server never answering, and its window goes straight past the launch screen
//! to the shell, on that state: the rail, the sidebar and the open channel, while the
//! connection is still trying. A saved copy whose key is gone from the keychain is never wiped
//! by itself: a banner offers to start fresh, which asks first (G84). Headless (GPUI's test
//! platform).

#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;

use gpui::TestAppContext;
use kizuna_session::{Event, MemoryStores, Push, Status, init_as_server_keeping};
use support::admin::press;
use support::world::{answer_channels, connected, workspace};
use support::{TestServer, find, kit, poke, snapshot, stage, window};

/// A run that sees "acme" with #general and #design, and keeps what it saw (as the app does
/// as it quits).
fn first_run(stores: &MemoryStores, cx: &mut TestAppContext) {
    let server = TestServer::default();
    let session = cx.update(|cx| {
        init_as_server_keeping(Box::new(server.clone()), Arc::new(stores.clone()), cx)
    });
    let (view, cx) = window(&session, cx);
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    server.say(Event::Pushed(Push::WorkspaceCreated(workspace("acme"))));
    poke(&session, cx);
    answer_channels(&server, &session, "acme", cx);
    session.update(cx, |s, _| s.keep_snapshots_now());
}

#[gpui::test]
fn offline_the_app_opens_on_the_last_state(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    first_run(&stores, cx);

    // The next run: the server never answers.
    let server = TestServer::default();
    let session = cx.update(|cx| {
        init_as_server_keeping(Box::new(server.clone()), Arc::new(stores.clone()), cx)
    });
    assert!(session.read_with(cx, |s, _| s.opened_from_cache()));
    let (view, cx) = window(&session, cx);
    assert_eq!(stage(&view, cx), "main", "no wait for the network");
    assert_eq!(
        session.read_with(cx, |s, _| s.status()),
        Status::Connecting,
        "still trying"
    );

    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        find(&tree, "Navigation", |l| l == "Workspaces").is_some(),
        "{outline}"
    );
    assert!(
        find(&tree, "ListBoxOption", |l| l == "acme").is_some(),
        "{outline}"
    );
    for channel in ["general", "design"] {
        assert!(
            find(&tree, "TreeItem", |l| l.starts_with(channel)).is_some(),
            "{channel}: {outline}"
        );
    }
    assert!(
        find(&tree, "Heading", |l| l == "general").is_some(),
        "{outline}"
    );
}

#[gpui::test]
fn with_nothing_kept_the_launch_waits_for_the_connection(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    let server = TestServer::default();
    let session = cx.update(|cx| {
        init_as_server_keeping(Box::new(server.clone()), Arc::new(stores.clone()), cx)
    });
    assert!(!session.read_with(cx, |s, _| s.opened_from_cache()));
    let (view, cx) = window(&session, cx);
    assert_eq!(stage(&view, cx), "launch");
}

/// The test person `init_as_server_keeping` signs in.
const ADA: &str = "00000000-0000-7000-8000-000000000001";

/// Whether the window shows the "can't open what it saved" banner.
fn asks_to_start_fresh(cx: &mut gpui::VisualTestContext) -> bool {
    let tree = snapshot(cx);
    let said = tree.root.walk().into_iter().any(|(_, n)| {
        n.label
            .as_deref()
            .is_some_and(|l| l.contains("can't open what it saved on this device"))
    });
    let action = find(&tree, "Button", |l| l == "Start fresh").is_some();
    assert_eq!(said, action, "{}", tree.root.outline());
    said
}

/// Whether the "Start fresh?" question is open.
fn asked(cx: &mut gpui::VisualTestContext) -> bool {
    find(&snapshot(cx), "AlertDialog", |l| l == "Start fresh?").is_some()
}

#[gpui::test]
fn a_saved_copy_whose_key_is_gone_waits_for_the_person_to_start_fresh(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    stores.lose_key("http://127.0.0.1:9", ADA);
    let server = TestServer::default();
    let session = cx.update(|cx| {
        init_as_server_keeping(Box::new(server.clone()), Arc::new(stores.clone()), cx)
    });
    let (_view, cx) = window(&session, cx);
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert!(asks_to_start_fresh(cx));
    assert!(stores.has("http://127.0.0.1:9", ADA), "kept, untouched");

    // It asks first; Cancel keeps the copy.
    press("Start fresh", cx);
    assert!(asked(cx), "{}", snapshot(cx).root.outline());
    assert!(
        session.read_with(cx, |s, _| s.local_lost()),
        "nothing deleted yet"
    );
    press("Cancel", cx);
    cx.run_until_parked();
    assert!(!asked(cx));
    assert!(session.read_with(cx, |s, _| s.local_lost()));
    assert!(stores.has("http://127.0.0.1:9", ADA), "still kept");

    press("Start fresh", cx);
    assert!(asked(cx));
    press("Start fresh", cx);
    cx.run_until_parked();
    assert!(!session.read_with(cx, |s, _| s.local_lost()));
    assert!(!asks_to_start_fresh(cx));
}
