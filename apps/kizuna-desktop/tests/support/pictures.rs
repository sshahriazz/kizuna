//! Pictures read through the session from the server's download endpoint ([`super::files`]),
//! for the picture tests (`pictures_live`, `picture_links`).

use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::MediaCommand;
use kizuna_desktop::app_view::AppView;
use kizuna_session::{AttachmentId, Command, Event, Push, Session};
use kizuna_ui_kit::media;

use super::files::{Files, give_links};
use super::world::{answer_channels, connected, workspace};
use super::{TestServer, kit, poke, stage, window};

/// A signed-in window whose files come from `files`, "acme" open at #general (its picture
/// `icon`).
pub fn files_window<'a>(
    files: &Files,
    icon: Option<AttachmentId>,
    cx: &'a mut TestAppContext,
) -> (
    Entity<AppView>,
    TestServer,
    Entity<Session>,
    &'a mut VisualTestContext,
) {
    kit(cx);
    let server = TestServer::default();
    let backend = Box::new(server.clone());
    let session = cx.update(|cx| kizuna_session::init_as_server_at(backend, &files.base, cx));
    let (view, cx) = window(&session, cx);
    cx.update(|window, _| window.set_window_title("Kizuna"));
    server.say(Event::Status(connected(10)));
    poke(&session, cx);
    assert_eq!(stage(&view, cx), "main");
    let mut acme = workspace("acme");
    acme.about.icon = icon;
    server.say(Event::Pushed(Push::WorkspaceCreated(acme)));
    poke(&session, cx);
    answer_channels(&server, &session, "acme", cx);
    (view, server, session, cx)
}

/// What the picture cache holds.
pub fn cache(cx: &mut VisualTestContext) -> media::Snapshot {
    cx.update(|_, cx| media::snapshot(cx))
}

/// Gives the links asked for and lets the pictures load (read off the UI thread, decoded,
/// drawn), until `ready` are.
pub fn load(
    ready: usize,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let mut answered = Vec::new();
    for _ in 0..40 {
        give_links(server, session, &mut answered, cx);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if cache(cx).ready >= ready {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
        cx.executor().advance_clock(Duration::from_millis(1_100));
        cx.run_until_parked();
    }
    panic!("the pictures didn't load: {:?}", cache(cx).ready);
}

/// A link ask for `file`.
pub fn asked_link(server: &TestServer, file: AttachmentId) -> bool {
    server
        .sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&file))
        })
        .is_some()
}
