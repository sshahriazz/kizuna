//! Pictures: image attachments, avatar pictures and link-card images (docs/04 §9.10, §9.7),
//! decoded and scaled down off the main thread to the size they are drawn, kept in a bounded
//! cache, and freed from GPUI's atlas when they leave view (docs/CLIENT-WORK.md, design rules;
//! finding A1: GPUI decodes every picture at full size and keeps it).
//!
//! Screens draw a picture with [`picture`] (or hand [`image_source`] to GPUI's `img()`), never
//! with `img()` on a path or bytes. A [`MediaSource`] is a stable key and where the bytes are.
//!
//! - **Threading.** A picture asks the cache for its source at its box in device pixels (its
//!   logical size × the window's scale). A size not decoded yet files a load and returns at
//!   once; the read, decode, crop and box-filter downscale run on GPUI's background executor,
//!   at most [`Limits::decodes`] at a time, the most recently drawn first. The result comes
//!   back on the main thread, is filed, and the views that drew the load are told to draw
//!   again. Running decodes are never kept or cancelled: a result whose load was dropped
//!   meanwhile is matched by id and thrown away.
//! - **Keys.** A source's key and the size it is decoded at (`width × height` in device
//!   pixels and the fit): the same source drawn at two sizes, or on two displays, is two
//!   entries. While one size decodes, another decoded size of the same picture is drawn.
//! - **Bound.** [`Limits::bytes`] of decoded pixels and [`Limits::pictures`] entries
//!   (failures included), beyond what was drawn within the hold ([`Limits::hold`], two of
//!   the emoji clock's periods): a picture drawn in the last frame, or within the hold (what
//!   animates), is never evicted. Loads waiting for a decode are capped at
//!   [`Limits::waiting`]; past it the least recently drawn (never one the last frame asked
//!   for) are dropped, and their views ask again if they still show them.
//! - **Eviction.** After each frame that drew a picture, least recently drawn first.
//! - **Atlas.** After each frame, every decoded picture that wasn't drawn in it is dropped
//!   from every window's atlas (`App::drop_image`): GPUI frees the tile at once, or, while a
//!   window still paints it (a view reused from an earlier frame), when it stops. It stays
//!   decoded in the cache, so coming back costs an upload, not a decode.
//!
//! [`snapshot`] reads what the cache holds, for tests and diagnostics.

mod attachment;
mod attachment_preview;
pub mod blurhash;
mod bytes;
mod cache;
mod decode;
mod gallery;
mod held_key;
mod limits;
mod picture;
mod preview;
mod preview_file;
mod source;
mod square;
mod store;
#[cfg(test)]
mod tests;
pub mod thumbnail;

use gpui::{App, ImageCacheError, ImageId, ImageSource, Pixels, SharedString, Size, Window};

pub use attachment::{FileCard, OnSave, SaveAct, SaveLook, SaveWords, file_card};
pub use decode::read_capped;
pub use gallery::{
    Attachments, GridImage, ImageGrid, attachments, cell_corners, cell_size, image_grid,
};
pub use limits::Limits;
pub use picture::{Picture, picture};
pub use preview_file::{
    FILE_CARD, FilePreview, OnPreview, Opened as PreviewOpened, PreviewLook, PreviewTarget,
};
pub use source::{Fetch, Fetched, Fit, MediaSource, Readiness, fit_within};
pub use square::{
    SIDE_MAX as PICTURE_SIDE_MAX, SIDE_MIN as PICTURE_SIDE_MIN, SIZE_MAX as PICTURE_SIZE_MAX,
    Square, SquareError, make_square, pictures_folder, square_png,
};
pub(crate) use store::{Shown, hold, sweeps};

/// What the cache holds now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Pictures decoded and kept.
    pub ready: usize,
    /// Of those, the ones drawn since they last left view (their tiles may be on an atlas).
    pub shown: usize,
    /// Loads waiting for a decode.
    pub waiting: usize,
    /// Decodes running.
    pub decoding: usize,
    /// Pictures that couldn't be loaded (until retried).
    pub failed: usize,
    /// Bytes of decoded pixels kept.
    pub bytes: usize,
    /// Every decoded picture: its id on the atlas, and its size in device pixels.
    pub images: Vec<(ImageId, (u32, u32))>,
}

/// What the app's picture cache holds now.
#[must_use]
pub fn snapshot(cx: &App) -> Snapshot {
    let counts = store::counts(cx);
    let images = store::decoded(cx)
        .iter()
        .map(|image| {
            let size = image.size(0);
            (image.id, (u32::from(size.width), u32::from(size.height)))
        })
        .collect();
    Snapshot {
        ready: counts.ready,
        shown: counts.shown,
        waiting: counts.waiting,
        decoding: counts.decoding,
        failed: counts.failed,
        bytes: counts.bytes,
        images,
    }
}

/// `source` as its loader made it (up to `MAX_SIDE` a side, never scaled), in the
/// view being drawn, with no skeleton block: the kit's own art, already drawn at the size it is
/// shown (emoji sheets and stills, `crate::emoji`). Filed and kept like any picture.
pub(crate) fn request_whole(source: &MediaSource, window: &mut Window, cx: &mut App) -> Shown {
    let want = source::Want {
        width: source::MAX_SIDE,
        height: source::MAX_SIDE,
        fit: Fit::Contain,
        animate: false,
    };
    store::request_want(source, want, std::time::Duration::ZERO, window, cx)
}

/// Sets how much the picture cache keeps and how many decodes run at once; it comes within
/// the new limits after the next frame that draws a picture.
pub fn set_limits(limits: Limits, cx: &mut App) {
    store::set_limits(limits, cx);
}

/// The picture cache's limits.
#[must_use]
pub fn limits(cx: &App) -> Limits {
    store::limits(cx)
}

/// Forgets that `source` couldn't be loaded, so it loads again the next time it is drawn
/// ("Try again" does this). Whether it had failed.
pub fn retry(source: &MediaSource, cx: &mut App) -> bool {
    store::retry(source, cx)
}

/// Forgets every picture held but the kit's own art, decoded or read: the account they were
/// shown to signed out.
pub fn clear(cx: &mut App) {
    store::clear(cx);
}

/// `source`'s size at its source, in pixels, once any size of it has been decoded: what an
/// attachment's box is fitted from ([`fit_within`]) when the host doesn't already know it.
#[must_use]
pub fn source_size(source: &MediaSource, cx: &App) -> Option<(u32, u32)> {
    store::source_size(source, cx)
}

/// `source` for GPUI's `img()`, decoded at `size` (logical pixels) filled by `fit`: for a
/// component that keeps its own `img()` (its loading and fallback slots, which GPUI shows only
/// on an `img` with an id, after its own delay). Give `img()` the same size.
#[must_use]
pub fn image_source(source: &MediaSource, size: Size<Pixels>, fit: Fit) -> ImageSource {
    let source = source.clone();
    ImageSource::from(move |window: &mut Window, cx: &mut App| {
        match store::request(&source, size, fit, window, cx) {
            Shown::Ready(image) => Some(Ok(image)),
            Shown::Loading { .. } => None,
            Shown::Failed => Some(Err(ImageCacheError::Asset(SharedString::new_static(
                "the picture couldn't be loaded",
            )))),
        }
    })
}
