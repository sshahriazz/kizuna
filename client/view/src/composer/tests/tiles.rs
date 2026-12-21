//! The attachment tray's tiles, from the uploads store.

use kizuna_client_core::backend::media::{FileState, MediaFile, UploadTicket, upload_path};
use kizuna_client_core::backend::{ApiError, BackendError, ErrorCode, MediaReply, Moment, Reply};
use kizuna_client_store::{UploadFor, UploadId, Uploads};

use super::super::tiles::tiles;
use super::super::{Tile, TileState};
use super::general;
use crate::tests::id;

fn add(u: &mut Uploads, name: &str, size: u64) -> UploadId {
    u.add(
        UploadFor::File(general()),
        format!("/tmp/{name}"),
        name.into(),
        size,
    )
}

/// `name` begun as command `command`, its bytes going.
fn sending(u: &mut Uploads, name: &str, size: u64, command: u64) -> UploadId {
    let upload = add(u, name, size);
    u.asked(upload, command);
    let ticket = UploadTicket {
        file: id(name),
        path: upload_path(id(name)),
        token: "t".into(),
        expires_at_ms: 1,
    };
    let begun: Result<Reply, BackendError> = Ok(Reply::Media(MediaReply::UploadBegun(ticket)));
    u.replied(command, &begun, Moment::ZERO);
    upload
}

fn only(u: &Uploads) -> Tile {
    tiles(u, general()).into_iter().next().expect("a tile")
}

#[test]
fn a_file_on_its_way_shows_how_far() {
    let mut u = Uploads::default();
    add(&mut u, "design.fig", 4_800_000);
    let tile = only(&u);
    assert_eq!(tile.state, TileState::Uploading { permille: 0 });
    assert_eq!(tile.detail, "0.0 of 4.8 MB");
    assert!(!tile.image);

    let mut u = Uploads::default();
    let upload = sending(&mut u, "design.fig", 4_800_000, 1);
    assert!(u.progress(upload, 1_200_000));
    let tile = only(&u);
    assert_eq!(tile.state, TileState::Uploading { permille: 250 });
    assert_eq!(tile.detail, "1.2 of 4.8 MB");
    assert_eq!(tile.progress_label, "Uploading design.fig");
    assert_eq!(tile.remove_label, "Remove design.fig");
    assert_eq!(tile.a11y_label, "design.fig, 1.2 of 4.8 MB");
}

#[test]
fn a_file_in_shows_its_kind_and_size() {
    let mut u = Uploads::default();
    let upload = sending(&mut u, "photo.png", 2_400_000, 1);
    let file = MediaFile {
        id: id("photo.png"),
        channel: Some(general()),
        state: FileState::Ready,
        filename: "photo.png".into(),
        content_type: "image/png".into(),
        size_bytes: 2_400_000,
        width: 64,
        height: 48,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    };
    u.finished(upload, Ok(file), Moment::ZERO);
    let tile = only(&u);
    assert_eq!(tile.state, TileState::Ready);
    assert_eq!(tile.detail, "PNG · 2.4 MB");
    assert!(tile.image);
    assert_eq!(tile.picture, None, "no preview: the original is never read");
    u.show_as(upload, "/cache/previews/preview-1.jpg".into());
    assert_eq!(
        only(&u).picture.as_deref(),
        Some("/cache/previews/preview-1.jpg"),
        "its preview"
    );
}

#[test]
fn a_file_given_up_on_says_so_and_why() {
    let mut u = Uploads::default();
    let upload = add(&mut u, "big.mov", 10);
    u.asked(upload, 3);
    let refused: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Forbidden, "Not here.").into());
    u.replied(3, &refused, Moment::ZERO);
    let tile = only(&u);
    assert_eq!(
        tile.state,
        TileState::Failed {
            why: "Not here.".into()
        }
    );
    assert_eq!(tile.detail, "Couldn't upload.");
    assert_eq!(tile.a11y_label, "big.mov, Couldn't upload. Not here.");
    assert!(!tile.image, "a .mov isn't a picture");
}

#[test]
fn only_this_channels_files_and_in_order() {
    let mut u = Uploads::default();
    add(&mut u, "a.txt", 1);
    u.add(
        UploadFor::File(id("elsewhere")),
        "/tmp/x".into(),
        "x.txt".into(),
        1,
    );
    add(&mut u, "b.txt", 1);
    let names: Vec<String> = tiles(&u, general()).into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["a.txt", "b.txt"]);
}
