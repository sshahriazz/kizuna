//! What the Profile picture's tests share: the test picture, choosing it, its upload ending,
//! the server's download link for it, and what the avatar draws.

use std::path::PathBuf;

use gpui::{Entity, VisualTestContext};
use kizuna_client_core::backend::media::{
    DownloadLink, DownloadLinks, FileState, MediaFile, PictureFor, PictureKind, UploadTicket,
    download_path, upload_path,
};
use kizuna_client_core::backend::{AttachmentId, MediaCommand, MediaReply, ProfilePatch};
use kizuna_client_view::settings::words;
use kizuna_feature_settings::SettingsScreen;
use kizuna_session::{Command, Event, Intent, MediaIntent, Reply, Session};

use super::profile::patch_sent;
use super::{answer, press};
use crate::support::world::id;
use crate::support::{NOW_MS, TestServer, find, poke, snapshot};

/// The test picture: a PNG 128 pixels square.
pub fn test_picture() -> PathBuf {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../deploy/desktop/icons/dev/linux-128.png");
    assert!(path.exists(), "the test picture is at {}", path.display());
    path
}

/// The test picture's bytes, as the server keeps them.
pub fn test_picture_bytes() -> Vec<u8> {
    std::fs::read(test_picture()).unwrap()
}

pub fn begin(c: &Command) -> bool {
    matches!(c, Command::Media(MediaCommand::BeginPicture(_)))
}

/// Upload picture, and the system's open panel answered with the test picture.
pub fn choose_picture(server: &TestServer, cx: &mut VisualTestContext) {
    let chosen = test_picture();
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

/// The server lets the upload begin, the bytes go (as the session's sender reports it), and
/// the engine puts the file to use on your profile: the file.
pub fn upload_ends(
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

/// The server answers the last ask for `file`'s download link with one, good for an hour.
pub fn give_link(
    server: &TestServer,
    session: &Entity<Session>,
    file: AttachmentId,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&file))
        })
        .expect("the avatar's link was asked for");
    let links = DownloadLinks {
        links: vec![DownloadLink {
            file,
            path: format!("{}?token=t", download_path(file)),
            expires_at_ms: NOW_MS + 3_600_000,
        }],
        refused: Vec::new(),
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Media(MediaReply::DownloadLinks(links))),
    ));
    poke(session, cx);
}

/// The cache key of the picture the avatar draws (`avatar:<file>` for the server's copy).
pub fn drawn(screen: &Entity<SettingsScreen>, cx: &mut VisualTestContext) -> Option<String> {
    screen.read_with(cx, |s, cx| {
        s.profile_picture(cx).map(|p| p.key().to_string())
    })
}

/// The size of the picture the avatar draws, once it has been decoded: it is on screen.
pub fn decoded(screen: &Entity<SettingsScreen>, cx: &mut VisualTestContext) -> Option<(u32, u32)> {
    cx.update(|_, cx| {
        let source = screen.read(cx).profile_picture(cx)?;
        kizuna_ui_kit::media::source_size(&source, cx)
    })
}

/// Whether `words` were said in the window's live region.
pub fn heard(words: &str, cx: &mut VisualTestContext) -> bool {
    find(&snapshot(cx), "Status", |l| l == words).is_some()
}
