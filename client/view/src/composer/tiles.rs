//! The attachment tray's tiles (docs/04 §9.3 "Upload tile"), from the
//! uploads of one channel's composer ([`Topic::Uploads`]).
//!
//! [`Topic::Uploads`]: kizuna_client_engine::Topic::Uploads

use kizuna_client_core::backend::ChannelId;
use kizuna_client_store::{Upload, UploadState, Uploads};

use super::{Tile, TileState, words};

/// The picture formats the server takes as images (by extension until the
/// bytes are in, then by what the server sniffed).
const IMAGE_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "heic", "avif"];

/// Every file of `channel`'s composer, in the order attached.
pub(super) fn tiles(uploads: &Uploads, channel: ChannelId) -> Vec<Tile> {
    uploads.in_channel(channel).map(tile).collect()
}

/// Thousandths of `sent` out of `total` (a file of 0 bytes is done).
fn permille(sent: u64, total: u64) -> u16 {
    if total == 0 {
        return 1000;
    }
    let p = u128::from(sent.min(total)) * 1000 / u128::from(total);
    u16::try_from(p).unwrap_or(1000)
}

fn is_image(upload: &Upload) -> bool {
    if let UploadState::Ready(file) = &upload.state
        && !file.content_type.is_empty()
    {
        return file.content_type.starts_with("image/");
    }
    upload
        .filename
        .rsplit_once('.')
        .is_some_and(|(_, ext)| IMAGE_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

fn tile(upload: &Upload) -> Tile {
    let name = upload.filename.clone();
    let total = upload.size_bytes;
    let (state, detail) = match &upload.state {
        UploadState::Ready(file) => (TileState::Ready, words::ready(&name, file.size_bytes)),
        UploadState::Failed(why) => (
            TileState::Failed { why: why.clone() },
            words::UPLOAD_FAILED.to_owned(),
        ),
        UploadState::Sending { sent, .. } => (
            TileState::Uploading {
                permille: permille(*sent, total),
            },
            words::progress(*sent, total),
        ),
        UploadState::Held | UploadState::Beginning(_) | UploadState::Again { .. } => (
            TileState::Uploading { permille: 0 },
            words::progress(0, total),
        ),
    };
    let a11y_label = match &state {
        TileState::Failed { why } => words::tile_spoken(&name, &format!("{detail} {why}")),
        _ => words::tile_spoken(&name, &detail),
    };
    Tile {
        id: upload.id,
        image: is_image(upload),
        // Its preview (640 px at most), never the original.
        picture: upload.shown.clone().filter(|_| is_image(upload)),
        progress_label: words::uploading(&name),
        remove_label: words::remove(&name),
        a11y_label,
        detail,
        state,
        name,
    }
}
