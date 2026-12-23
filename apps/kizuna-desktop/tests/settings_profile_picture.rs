//! Settings → Profile → Picture (G25), headless: a chosen picture is made on this device and
//! uploaded (a bar says how far); "Picture saved." is heard only once your profile has this
//! device's picture, and from then on the avatar is the server's copy, read once its download
//! link is known and drawn, also after Settings is closed and opened again; a read that failed
//! is read again once the connection is back. An upload given up on, or a picture your profile
//! wouldn't take, says why with Try again; Remove drops either, and removes the picture your
//! profile has (heard).

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::{TestAppContext, VisualTestContext};
use kizuna_client_core::backend::ProfilePatch;
use kizuna_client_core::backend::media::PictureFor;
use kizuna_client_view::settings::words;
use kizuna_session::{ApiError, BackendError, ErrorCode, Event, IdentityReply, Push, Status};
use settings_support::picture::{
    begin, choose_picture, decoded, drawn, give_link, heard, test_picture_bytes, upload_ends,
};
use settings_support::profile::{ada, open_profile, patch_sent, update};
use settings_support::{answer, labelled, press, screen};
use support::files::Files;
use support::world::{connected, id, shell, shell_window, shell_window_at};
use support::{find, snapshot};

/// The test picture's size: drawn once it is this.
const SQUARE: Option<(u32, u32)> = Some((128, 128));

#[gpui::test]
fn an_uploaded_picture_is_drawn_from_the_server_after_reopening(cx: &mut TestAppContext) {
    let files = Files::start(test_picture_bytes());
    let (view, server, session, cx) = shell_window_at(cx, &files.base);
    let open = open_profile(&view, &server, &session, ada(), cx);

    choose_picture(&server, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l == words::PICTURE_UPLOADING),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == words::REMOVE_PICTURE).is_some(),
        "{outline}"
    );
    let made = drawn(&open, cx).expect("the picture made here is drawn while it goes");
    assert!(!made.starts_with("avatar:"), "{made}");

    let file = upload_ends(&server, &session, cx);
    assert!(
        !heard(words::PICTURE_SAVED, cx),
        "not saved until your profile has it"
    );
    let mut with = ada();
    with.avatar = Some(file);
    answer(
        &server,
        &session,
        update,
        IdentityReply::Profile(with.clone()).into(),
        cx,
    );
    assert!(
        heard(words::PICTURE_SAVED, cx),
        "{}",
        snapshot(cx).root.outline()
    );
    // The server's copy, read once its link is known, and drawn.
    give_link(&server, &session, file, cx);
    let server_copy = format!("avatar:{file}");
    assert_eq!(drawn(&open, cx), Some(server_copy.clone()));
    assert_eq!(decoded(&open, cx), SQUARE, "the server's copy is drawn");
    assert_eq!(files.served(), 1, "read once");

    // Closed and opened again: the server's copy, not the initials.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(screen(&shell(&view, cx), cx).is_none(), "Settings closed");
    let reopened = open_profile(&view, &server, &session, with, cx);
    assert_eq!(drawn(&reopened, cx), Some(server_copy));
    assert_eq!(decoded(&reopened, cx), SQUARE);
    assert!(labelled(&snapshot(cx), |l| l == words::PICTURE_SET));
}

#[gpui::test]
fn a_read_that_failed_is_drawn_once_the_connection_is_back(cx: &mut TestAppContext) {
    let files = Files::start(test_picture_bytes());
    let (view, server, session, cx) = shell_window_at(cx, &files.base);
    let file = id("avatar");
    let mut with = ada();
    with.avatar = Some(file);
    let open = open_profile(&view, &server, &session, with, cx);
    assert_eq!(
        drawn(&open, cx),
        None,
        "never read before its link is known"
    );

    // Its link comes, but the read fails: the initials stay.
    files.fail_next(1);
    give_link(&server, &session, file, cx);
    assert_eq!(decoded(&open, cx), None);
    assert_eq!(
        cx.update(|_, cx| kizuna_ui_kit::media::snapshot(cx).failed),
        1
    );

    // Offline, then back: it is read again, and drawn (no restart, no Try again).
    server.say(Event::Status(Status::Offline));
    support::poke(&session, cx);
    server.say(Event::Status(connected(20)));
    support::poke(&session, cx);
    assert_eq!(
        decoded(&open, cx),
        SQUARE,
        "drawn once the connection is back"
    );
    assert_eq!(files.served(), 1);
}

#[gpui::test]
fn a_picture_your_profile_refuses_says_why_and_try_again_uses_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);
    choose_picture(&server, cx);
    let file = upload_ends(&server, &session, cx);

    // Another device sets a picture meanwhile: not this device's, so nothing is said.
    let mut elsewhere = ada();
    elsewhere.avatar = Some(id("elsewhere"));
    server.say(Event::Pushed(Push::ProfileUpdated(elsewhere)));
    support::poke(&session, cx);
    assert!(!heard(words::PICTURE_SAVED, cx), "another device's picture");

    let used = server.sent(update).unwrap();
    let error = ApiError::new(ErrorCode::Invalid, "That picture can't be used.");
    server.say(Event::Reply(used, Err(BackendError::Api(error))));
    support::poke(&session, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        labelled(&tree, |l| l.starts_with(words::PICTURE_NOT_USED)
            && l.ends_with("That picture can't be used.")),
        "{outline}"
    );
    assert!(!heard(words::PICTURE_SAVED, cx), "{outline}");

    // Try again: the same file is put to use again, and this time it is.
    press("Try again", cx);
    assert_eq!(server.all_sent(update).len(), 2, "put to use again");
    assert_eq!(patch_sent(&server), Some(ProfilePatch::picture(Some(file))));
    let mut with = ada();
    with.avatar = Some(file);
    answer(
        &server,
        &session,
        update,
        IdentityReply::Profile(with).into(),
        cx,
    );
    let tree = snapshot(cx);
    assert!(heard(words::PICTURE_SAVED, cx), "{}", tree.root.outline());
    assert!(!labelled(&tree, |l| l.starts_with(words::PICTURE_NOT_USED)));
}

#[gpui::test]
fn remove_drops_a_picture_your_profile_refused(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);
    choose_picture(&server, cx);
    upload_ends(&server, &session, cx);
    let used = server.sent(update).unwrap();
    let error = ApiError::new(ErrorCode::Invalid, "That picture can't be used.");
    server.say(Event::Reply(used, Err(BackendError::Api(error))));
    support::poke(&session, cx);
    assert!(labelled(&snapshot(cx), |l| l.starts_with(words::PICTURE_NOT_USED)));

    // Remove: the refused picture is dropped, so Try again can't bring it back.
    press(words::REMOVE_PICTURE, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(
        !labelled(&tree, |l| l.starts_with(words::PICTURE_NOT_USED)),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == "Try again").is_none(),
        "{outline}"
    );
    assert!(
        session.read_with(cx, |s, _| s.uploads().unused(PictureFor::Avatar).is_none()),
        "dropped"
    );
    assert_eq!(
        server.all_sent(update).len(),
        1,
        "your profile had no picture to take off"
    );
}

#[gpui::test]
fn a_failed_upload_tries_again_and_remove_drops_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);
    choose_picture(&server, cx);

    let began = server.sent(begin).unwrap();
    let error = ApiError::new(ErrorCode::Invalid, "That file is too big.");
    server.say(Event::Reply(began, Err(BackendError::Api(error))));
    support::poke(&session, cx);
    let failed = |cx: &mut VisualTestContext| {
        labelled(&snapshot(cx), |l| {
            l.starts_with(words::PICTURE_FAILED) && l.ends_with("That file is too big.")
        })
    };
    assert!(failed(cx), "{}", snapshot(cx).root.outline());

    // Try again: it begins again.
    press("Try again", cx);
    assert_eq!(server.all_sent(begin).len(), 2, "begun again");
    let began = server.sent(begin).unwrap();
    let error = ApiError::new(ErrorCode::Invalid, "That file is too big.");
    server.say(Event::Reply(began, Err(BackendError::Api(error))));
    support::poke(&session, cx);
    assert!(failed(cx));

    // Remove: the upload is dropped (nothing to take off your profile), and Try again goes.
    press(words::REMOVE_PICTURE, cx);
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(!failed(cx), "{outline}");
    assert!(
        session.read_with(cx, |s, _| s.uploads().picture(PictureFor::Avatar).is_none()),
        "the upload was dropped"
    );
    assert!(server.sent(update).is_none(), "your profile had no picture");
    assert!(
        find(&tree, "Button", |l| l == "Try again").is_none(),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == words::REMOVE_PICTURE).is_none(),
        "{outline}"
    );
}

#[gpui::test]
fn remove_picture_clears_it_and_is_heard(cx: &mut TestAppContext) {
    let files = Files::start(test_picture_bytes());
    let (view, server, session, cx) = shell_window_at(cx, &files.base);
    let mut with = ada();
    with.avatar = Some(id("avatar"));
    let open = open_profile(&view, &server, &session, with, cx);
    give_link(&server, &session, id("avatar"), cx);
    assert!(labelled(&snapshot(cx), |l| l == words::PICTURE_SET));
    assert_eq!(decoded(&open, cx), SQUARE);

    press(words::REMOVE_PICTURE, cx);
    assert_eq!(patch_sent(&server), Some(ProfilePatch::picture(None)));
    answer(
        &server,
        &session,
        update,
        IdentityReply::Profile(ada()).into(),
        cx,
    );
    let tree = snapshot(cx);
    let outline = tree.root.outline();
    assert!(heard(words::PICTURE_REMOVED, cx), "{outline}");
    assert!(
        labelled(&tree, |l| l.starts_with("Your initials on ")),
        "{outline}"
    );
    assert!(
        find(&tree, "Button", |l| l == words::REMOVE_PICTURE).is_none(),
        "{outline}"
    );
    assert_eq!(drawn(&open, cx), None, "the initials");
}
