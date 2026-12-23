//! A message's files in the list (docs/04 §9.6 "Attachments"; slices 11.1, 11.2), live and
//! headless: a picture with a preview in the grid (named as v1 named it, waiting for its link,
//! whose link is asked for as the row is built, never as it is drawn), a PDF as a card with
//! Download, a video as a card whose Play says it is coming soon; the message's label counts
//! them. Download asks for the file's link and the card shows it coming down; its `x` stops it
//! and Download is back. Nowhere to keep previewed files, so no Preview (`file_previews`).

#![allow(clippy::unwrap_used)]

mod support;

use gpui::TestAppContext;
use kizuna_client_core::backend::Body;
use kizuna_session::{
    AttachmentId, ChatMessage, Command, Event, History, MessageKind, MessagingCommand,
    MessagingReply, Reply,
};
use support::admin::{outline, press};
use support::world::{id, shell_window};
use support::{NOW_MS, find, poke, snapshot};

use kizuna_client_core::backend::MediaCommand;
use kizuna_client_core::backend::media::{FilePreview, FileState, MediaFile};

/// A ready file of #general.
fn file(name: &str, filename: &str, content_type: &str, size_bytes: u64) -> MediaFile {
    MediaFile {
        id: id(name),
        channel: Some(id("general")),
        state: FileState::Ready,
        filename: filename.into(),
        content_type: content_type.into(),
        size_bytes,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    }
}

/// Aiko's message with a photo (previewed), a PDF and a video.
fn history() -> History {
    let mut photo = file("photo", "beach.jpg", "image/jpeg", 9_000_000);
    (photo.width, photo.height) = (4000, 3000);
    photo.preview = Some(FilePreview {
        id: id("photo-p"),
        content_type: "image/jpeg".into(),
        width: 640,
        height: 480,
    });
    let report = file("report", "report.pdf", "application/pdf", 4_800_000);
    let mut video = file("video", "teaser.mp4", "video/mp4", 12_400_000);
    video.duration_ms = 83_000;
    let mut m = ChatMessage::new(
        id("general"),
        id("m1"),
        1,
        id("aiko"),
        MessageKind::Text(Body::plain("Files from the trip")),
        NOW_MS - 60_000,
    );
    m.attachments = vec![photo, report, video];
    History {
        messages: vec![m],
        more_before: false,
        more_after: false,
        last_seq: 1,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    }
}

/// A link ask.
fn is_ask(c: &Command) -> bool {
    matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. }))
}

/// Whether a link was asked for `file`.
fn asked_link(server: &support::TestServer, file: AttachmentId) -> bool {
    server
        .sent(|c| {
            matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { files })
                if files.contains(&file))
        })
        .is_some()
}

#[gpui::test]
fn a_message_shows_its_files_and_downloads_one(cx: &mut TestAppContext) {
    let (_view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .expect("the open channel asked for its history");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history()))),
    ));
    poke(&session, cx);

    let tree = snapshot(cx);
    let all = tree.root.outline();
    assert!(
        find(&tree, "Image", |l| l
            .starts_with("Image beach.jpg, 4000 by 3000"))
        .is_some(),
        "the photo is in the grid:\n{all}"
    );
    assert!(
        find(&tree, "Group", |l| l == "File report.pdf, PDF · 4.8 MB").is_some(),
        "the PDF is a card:\n{all}"
    );
    assert!(find(&tree, "Button", |l| l == "Download report.pdf").is_some());
    assert!(
        find(&tree, "Group", |l| l.starts_with("Video teaser.mp4")).is_some(),
        "the video is a card:\n{all}"
    );
    assert!(find(&tree, "Button", |l| l == "Play").is_some_and(|n| !n.focusable));
    assert!(
        tree.root.walk().into_iter().any(|(_, n)| n
            .label
            .as_deref()
            .is_some_and(|l| l.contains("1 image, 2 files"))),
        "the message's label counts its files:\n{all}"
    );
    assert!(
        find(&tree, "Button", |l| l.starts_with("Preview")).is_none(),
        "nowhere to keep them: no Preview:\n{all}"
    );
    assert!(tree.problems().is_empty(), "{:?}", tree.problems());
    // Its preview's link is asked for as the row is built, once.
    assert!(asked_link(&server, id("photo-p")));
    let asks = || server.all_sent(is_ask).len();
    let before = asks();
    // Drawing again (a GIF playing draws every frame) asks nothing more.
    for _ in 0..5 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(asks(), before, "nothing is asked as rows are drawn");

    press("Download report.pdf", cx);
    poke(&session, cx);
    assert!(asked_link(&server, id("report")), "{}", outline(cx));
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Group", |l| l
            .starts_with("File report.pdf, PDF · 4.8 MB, downloading"))
        .is_some(),
        "{}",
        tree.root.outline()
    );
    press("Stop downloading report.pdf", cx);
    let tree = snapshot(cx);
    assert!(
        find(&tree, "Button", |l| l == "Download report.pdf").is_some(),
        "{}",
        tree.root.outline()
    );
}
