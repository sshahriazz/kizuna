//! Settings → Profile → Picture (G25), headless: a chosen picture is made on this device and
//! uploaded (a bar says how far); "Picture saved." is heard only once your profile has it, and
//! from then on the avatar is the server's copy, also after Settings is closed and opened again.
//! An upload given up on, or a picture your profile wouldn't take, says why with Try again;
//! Remove drops an upload given up on, and removes the picture your profile has (heard).

#![allow(clippy::unwrap_used)]

mod settings_support;
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use kizuna_client_core::backend::media::{
    FileState, MediaFile, PictureFor, PictureKind, UploadTicket, upload_path,
};
use kizuna_client_core::backend::{AttachmentId, MediaCommand, MediaReply, ProfilePatch};
use kizuna_client_view::settings::words;
use kizuna_feature_settings::SettingsScreen;
use kizuna_session::{
    ApiError, BackendError, Command, ErrorCode, Event, IdentityReply, Intent, MediaIntent, Reply,
    Session,
};
use settings_support::profile::{ada, open_profile, patch_sent, update};
use settings_support::{answer, labelled, press, screen};
use support::world::{id, shell, shell_window};
use support::{TestServer, find, snapshot};

fn begin(c: &Command) -> bool {
    matches!(c, Command::Media(MediaCommand::BeginPicture(_)))
}

/// Upload picture, and the system's open panel answered with a real picture.
fn choose_picture(server: &TestServer, cx: &mut VisualTestContext) {
    let chosen = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../deploy/desktop/icons/dev/linux-128.png");
    assert!(
        chosen.exists(),
        "the test picture is at {}",
        chosen.display()
    );
    let before = server.all_sent(begin).len();
    press(words::UPLOAD_PICTURE, cx);
    cx.simulate_path_prompt_response(|_| Some(vec![chosen.clone()]));
    cx.run_until_parked();
    assert_eq!(
        server.all_sent(begin).len(),
        before + 1,
        "the picture's upload began"
    );
}

/// The key of the picture the avatar draws (`avatar:<file>` for the server's copy).
fn drawn(screen: &Entity<SettingsScreen>, cx: &mut VisualTestContext) -> Option<String> {
    screen.read_with(cx, |s, cx| s.profile_picture(cx).map(|k| k.to_string()))
}

/// The server lets the upload begin, the bytes go (as the session's sender reports it), and
/// the engine puts the file to use on your profile: the file.
fn upload_ends(
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) -> AttachmentId {
    let file: AttachmentId = id("avatar");
    let ticket = UploadTicket {
        file,
        path: upload_path(file),
        token: "secret".into(),
        expires_at_ms: i64::MAX,
    };
    answer(
        server,
        session,
        begin,
        Reply::Media(MediaReply::UploadBegun(ticket)),
        cx,
    );
    let upload = session
        .read_with(cx, |s, _| {
            s.uploads().picture(PictureFor::Avatar).map(|u| u.id)
        })
        .expect("the upload is going");
    let done = MediaFile {
        id: file,
        channel: None,
        state: FileState::Ready,
        filename: "linux-128.png".into(),
        content_type: "image/png".into(),
        size_bytes: 10,
        width: 128,
        height: 128,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: Some(PictureKind::Avatar),
    };
    let finished = MediaIntent::UploadFinished {
        upload,
        result: Ok(done),
    };
    session.update(cx, |s, cx| {
        s.handle(Intent::Media(finished), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        patch_sent(server),
        Some(ProfilePatch::picture(Some(file))),
        "the uploaded file is put on your profile"
    );
    file
}

fn heard(words: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "Status", |l| l == words).is_some()
}

#[gpui::test]
fn an_uploaded_picture_is_drawn_from_the_server_after_reopening(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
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
    let server_copy = format!("avatar:{file}");
    assert_eq!(drawn(&open, cx), Some(server_copy.clone()));

    // Closed and opened again: the server's copy, not the initials.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(screen(&shell(&view, cx), cx).is_none(), "Settings closed");
    let reopened = open_profile(&view, &server, &session, with, cx);
    assert_eq!(drawn(&reopened, cx), Some(server_copy));
    assert!(labelled(&snapshot(cx), |l| l == words::PICTURE_SET));
}

#[gpui::test]
fn a_picture_your_profile_refuses_says_why_and_try_again_uses_it(cx: &mut TestAppContext) {
    let (view, server, session, cx) = shell_window(cx);
    open_profile(&view, &server, &session, ada(), cx);
    choose_picture(&server, cx);
    let file = upload_ends(&server, &session, cx);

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
    let (view, server, session, cx) = shell_window(cx);
    let mut with = ada();
    with.avatar = Some(id("avatar"));
    let open = open_profile(&view, &server, &session, with, cx);
    assert!(labelled(&snapshot(cx), |l| l == words::PICTURE_SET));
    assert!(drawn(&open, cx).is_some_and(|k| k.starts_with("avatar:")));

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
