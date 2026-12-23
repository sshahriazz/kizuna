//! Workspace pictures whose link ask failed (G125's follow-ups), headless: asked again once
//! the connection returns, and once due while it stays up.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::TestAppContext;
use kizuna_client_core::backend::MediaCommand;
use kizuna_session::{BackendError, Command, Event, Status};
use support::files::{Files, gif};
use support::pictures::{cache, files_window, load};
use support::world::{connected, id};
use support::{TestServer, poke};

#[gpui::test]
fn an_icon_whose_link_failed_is_asked_again_once_the_connection_returns(cx: &mut TestAppContext) {
    let files = Files::serve(gif(32, 1), "image/gif");
    let icon = id("acme-icon");
    let (_view, server, session, cx) = files_window(&files, Some(icon), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let asks = |server: &TestServer| {
        server.all_sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&icon))
        })
    };
    let first = *asks(&server).last().expect("the rail asked for its link");
    // The ask fails (the connection dropped): no link.
    server.say(Event::Reply(first, Err(BackendError::NotUnderstood)));
    server.say(Event::Status(Status::Offline));
    poke(&session, cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(
        asks(&server).len(),
        1,
        "not again while offline, nor in a loop"
    );
    assert_eq!(cache(cx).ready, 0, "its initials");

    // Back: asked again, and drawn.
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(asks(&server).len(), 2, "asked again on reconnecting");
    load(1, &server, &session, cx);
    assert_eq!(cache(cx).failed, 0);
    assert!(files.served() >= 1);
}

#[gpui::test]
fn an_icon_whose_link_ask_failed_is_asked_again_once_due_while_connected(cx: &mut TestAppContext) {
    let files = Files::serve(gif(32, 1), "image/gif");
    let icon = id("acme-icon");
    let (_view, server, session, cx) = files_window(&files, Some(icon), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let asks = |server: &TestServer| {
        server.all_sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&icon))
        })
    };
    let first = *asks(&server).last().expect("the rail asked for its link");
    // The ask fails; the connection stays up. Nothing else changes, nothing redraws.
    server.say(Event::Reply(first, Err(BackendError::NotUnderstood)));
    poke(&session, cx);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(asks(&server).len(), 1, "not again at once");
    // Once due, the rail is woken and asks again, by itself.
    cx.executor()
        .advance_clock(kizuna_session::LINK_ASK_AGAIN + Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(asks(&server).len(), 2, "asked again once due");
    load(1, &server, &session, cx);
    assert_eq!(cache(cx).failed, 0);
}
