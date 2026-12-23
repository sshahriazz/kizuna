//! A person's uploaded picture outside Settings (G39), headless: your own shows on the account
//! strip once your profile and its link come, though nothing tells the window to draw again.

#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use gpui::TestAppContext;
use kizuna_client_core::backend::{
    IdentityCommand, IdentityReply, MediaCommand, Profile, SessionStart,
};
use kizuna_session::{Command, Event, Reply, ServerInfo};
use support::files::{Files, gif, give_links};
use support::pictures::{asked_link, cache, files_window};
use support::poke;
use support::steps::me;
use support::world::id;

#[gpui::test]
fn your_picture_shows_outside_settings_by_itself(cx: &mut TestAppContext) {
    let files = Files::serve(gif(32, 1), "image/gif");
    let picture = id("my-picture");
    let (_view, server, session, cx) = files_window(&files, None, cx);
    // Signed in: your own profile is asked for, and comes with your picture.
    server.say(Event::Welcome(ServerInfo {
        server_version: "test".into(),
        protocol: 1,
        min_client_version: "0.0.0".into(),
        heartbeat_interval: std::time::Duration::from_secs(30),
        session_id: "test-session".into(),
        principal_id: Some(me()),
        start: SessionStart::New,
        presence_kept: false,
    }));
    poke(&session, cx);
    let asked = server
        .sent(|c| {
            matches!(c, Command::Identity(IdentityCommand::FetchProfiles { ids })
                if ids.contains(&me()))
        })
        .expect("your profile is asked for");
    let mut ada = Profile::new(me(), "ada", "Ada");
    ada.avatar = Some(picture);
    server.say(Event::Reply(
        asked,
        Ok(Reply::Identity(IdentityReply::Profiles(vec![ada]))),
    ));
    poke(&session, cx);
    assert!(asked_link(&server, picture), "drawn again: its link asked");
    assert_eq!(files.served(), 0, "nothing is read before the link");
    // The link comes; no window is refreshed here.
    let mut answered = Vec::new();
    give_links(&server, &session, &mut answered, cx);
    for _ in 0..40 {
        if cache(cx).ready > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert!(cache(cx).ready > 0, "it shows");
    assert_eq!(files.served(), 1, "read once, whatever sizes show it");
    let asks =
        server.all_sent(|c| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. })));
    assert_eq!(asks.len(), 1, "one ask");
}
