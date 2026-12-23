//! What was searched and opened lately is there the next time the app opens (G58), before the
//! server answers: ⌘F shows the recent searches, ⌘K the recent channels. Kept in the person's
//! own local database, so another person's launch has neither. Headless.

#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_view::search::words;
use kizuna_session::{Event, MemoryStores, Push, Session, init_as_server_keeping};
use support::world::{answer_channels, connected, workspace};
use support::{TestServer, find, kit, poke, snapshot, window};

fn run<'a>(
    stores: &MemoryStores,
    cx: &'a mut TestAppContext,
) -> (TestServer, Entity<Session>, &'a mut VisualTestContext) {
    let server = TestServer::default();
    let session = cx.update(|cx| {
        init_as_server_keeping(Box::new(server.clone()), Arc::new(stores.clone()), cx)
    });
    let (_, cx) = window(&session, cx);
    (server, session, cx)
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn outline(cx: &mut VisualTestContext) -> String {
    let tree = snapshot(cx);
    let dialog = find(&tree, "Dialog", |_| true).expect("the overlay is open");
    dialog.outline()
}

#[gpui::test]
fn recent_searches_and_channels_are_there_the_next_time(cx: &mut TestAppContext) {
    kit(cx);
    let stores = MemoryStores::default();
    {
        let (server, session, cx) = run(&stores, cx);
        server.say(Event::Status(connected(10)));
        poke(&session, cx);
        server.say(Event::Pushed(Push::WorkspaceCreated(workspace("acme"))));
        poke(&session, cx);
        answer_channels(&server, &session, "acme", cx);
        keys("secondary-k", cx);
        cx.simulate_input("design");
        keys("enter", cx);
        keys("secondary-f", cx);
        cx.simulate_input("rail spacing");
        keys("enter", cx);
        keys("escape escape", cx);
        session.update(cx, |s, _| s.keep_snapshots_now());
    }

    // The next run: the server never answers.
    let (_server, session, cx) = run(&stores, cx);
    assert!(session.read_with(cx, |s, _| s.opened_from_cache()));
    keys("secondary-f", cx);
    let search = outline(cx);
    assert!(
        search.contains(words::RECENT_SEARCHES) && search.contains("Button \"rail spacing\""),
        "{search}"
    );
    keys("escape", cx);
    keys("secondary-k", cx);
    let switcher = outline(cx);
    assert!(
        switcher.contains("Group \"Recent\"") && switcher.contains("design"),
        "{switcher}"
    );
}
