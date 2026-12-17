//! O5: the app opens on the last state. One run sees its workspace and channels and keeps them
//! in the person's local database (in memory here, as the app's would be on disk); the next run
//! starts with the server never answering, and its window goes straight past the launch screen
//! to the shell, on that state: the rail, the sidebar and the open channel, while the
//! connection is still trying. Headless (GPUI's test platform).

#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;

use gpui::TestAppContext;
use kizuna_session::{Event, MemoryStores, Push, Status, init_as_server_keeping};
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
        find(&tree, "Button", |l| l == "acme").is_some(),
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
