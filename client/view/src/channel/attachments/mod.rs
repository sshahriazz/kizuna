//! A message's files as its row shows them (docs/04 §9.6 "Attachments";
//! slices 11.1, 11.2): images in a grid at their own shape, everything
//! else as a file card (name, kind and size, Download); a video's or
//! audio's length on its card, its playing in place coming soon (owner
//! D4: the server can't stream them yet). Each says where its picture's
//! bytes are, how its download to this device stands, and what screen
//! readers hear for it.
//!
//! **Where a picture comes from.** Your own files sent from this device
//! this run are shown from where they were sent (nothing is read back).
//! Otherwise from the server: an animated kind (GIF, WebP) read whole
//! when small enough to play; else the preview its sender's app made
//! (11.2); else the original read whole when small enough and a kind the
//! app decodes. An image with none of these is shown as a file card.

pub mod words;

use std::hash::{Hash, Hasher};

use kizuna_client_core::backend::AttachmentId;
use kizuna_client_core::backend::media::{MediaFile, limits};
use kizuna_client_store::{Downloads, FileSaves, SaveFailure, SaveState, Uploads};

/// The most of an original read whole to show it in place (8 MB): past
/// it, only a preview shows.
pub const WHOLE_MAX: u64 = 8 * 1024 * 1024;

/// What a file is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    /// In the grid, at its own shape.
    Image,
    /// A card with its poster (11.2) and length; playing comes later.
    Video,
    /// A card with its length; playing comes later.
    Audio,
    /// A card.
    File,
}

/// Where a picture's bytes are.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PictureFrom {
    /// On this device: the file it was sent from (yours, this run).
    Local(String),
    /// On the server: file `file` (the original, or its preview), at most
    /// `max` bytes of it.
    Server { file: AttachmentId, max: u64 },
}

/// A picture to show for a file: an image, or a video's poster.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttachmentPicture {
    pub from: PictureFrom,
    /// Its shape, upright, in pixels (the box is fitted from it; never
    /// 0).
    pub width: u32,
    pub height: u32,
    /// It may move (a GIF or WebP read whole).
    pub animated: bool,
    /// A BlurHash to stand in while it loads (empty: none).
    pub blurhash: String,
    /// It can be read now: on this device, or its download link is known
    /// (until then it waits, drawn as its BlurHash or a skeleton, and
    /// nothing waits for a link off the UI thread).
    pub ready: bool,
}

/// The stores a message's files are drawn from.
#[derive(Debug, Clone, Copy)]
pub struct Stores<'a> {
    /// The files sent from here (shown from where they were sent).
    pub uploads: &'a Uploads,
    /// The download links (a server picture is read once its link is known).
    pub downloads: &'a Downloads,
    /// How each download to this device stands.
    pub saves: &'a FileSaves,
}

/// How a file's download to this device stands.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SaveView {
    /// Not downloaded (this run): Download.
    None,
    /// On its way: how far (thousandths), "1.2 of 4.8 MB", and the bar's
    /// name.
    Saving {
        permille: u16,
        detail: String,
        label: String,
    },
    /// In the Downloads folder at `path`: Open, Show in Finder.
    Saved { path: String },
    /// Given up on: why, and whether Try again may help.
    Failed { why: String, retry: bool },
}

/// One file on a message.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AttachmentView {
    pub file: AttachmentId,
    pub kind: AttachmentKind,
    /// As stored, or [`words::NAMELESS`]: cut in the middle when long.
    pub name: String,
    /// The name it is saved under (empty: the host names it).
    pub filename: String,
    /// "PDF · 2.4 MB", "MP4 · 12.4 MB · 1:23".
    pub details: String,
    pub size_bytes: u64,
    /// What shows for it: an image in the grid (none: a card), a video's
    /// poster on its card.
    pub picture: Option<AttachmentPicture>,
    pub save: SaveView,
    /// "Download report.pdf".
    pub download_label: String,
    /// "Open report.pdf".
    pub open_label: String,
    /// Why it can't play here yet (a video or audio).
    pub playback_soon: Option<&'static str>,
    /// "File, report.pdf, PDF · 2.4 MB"; with the download's state.
    pub a11y_label: String,
}

impl AttachmentView {
    /// Drawn in the image grid (else as a card).
    #[must_use]
    pub fn in_grid(&self) -> bool {
        self.kind == AttachmentKind::Image && self.picture.is_some()
    }
}

/// The files of a message, as its row shows them.
#[must_use]
pub fn views(files: &[MediaFile], stores: Stores<'_>) -> Vec<AttachmentView> {
    files.iter().map(|f| view(f, stores)).collect()
}

/// What of `files` their row shows, hashed into its signature: each
/// file (as sent: id, name, kind, size, preview), whether it was sent from
/// here, whether its picture's link is known, and how its download
/// stands.
pub fn sign(files: &[MediaFile], stores: Stores<'_>, h: &mut impl Hasher) {
    let Stores {
        uploads,
        downloads,
        saves,
    } = stores;
    for f in files {
        (f.id, &f.filename, &f.content_type, f.size_bytes).hash(h);
        (f.width, f.height, f.duration_ms, &f.blurhash).hash(h);
        f.preview
            .as_ref()
            .map(|p| (p.id, p.width, p.height))
            .hash(h);
        uploads.sent_file(f.id).map(|s| &s.source).hash(h);
        saves.get(f.id).map(|s| &s.state).hash(h);
        downloads.known(f.id).hash(h);
        f.preview.as_ref().map(|p| downloads.known(p.id)).hash(h);
    }
}

/// What a row's label says of its files ("2 images, 1 file"; empty for
/// none).
#[must_use]
pub fn spoken(files: &[AttachmentView]) -> String {
    let images = files.iter().filter(|f| f.in_grid()).count();
    words::count_spoken(images, files.len() - images)
}

/// The kind `file` is drawn as, from what the server sniffed (its name's
/// extension when that is empty).
#[must_use]
pub fn kind_of(file: &MediaFile) -> AttachmentKind {
    let sniffed = file.content_type.to_ascii_lowercase();
    let by_name = || {
        let ext = file
            .filename
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "avif" => "image/",
            "mp4" | "mov" | "webm" => "video/",
            "mp3" | "ogg" | "m4a" | "wav" => "audio/",
            _ => "",
        }
        .to_owned()
    };
    let class = if sniffed.is_empty() {
        by_name()
    } else {
        sniffed
    };
    if class.starts_with("image/") {
        AttachmentKind::Image
    } else if class.starts_with("video/") {
        AttachmentKind::Video
    } else if class.starts_with("audio/") {
        AttachmentKind::Audio
    } else {
        AttachmentKind::File
    }
}

/// The kinds the app decodes itself (the kit's decoder).
fn decodable(content_type: &str) -> bool {
    matches!(
        content_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp"
    )
}

/// The kinds that may move.
fn may_move(content_type: &str) -> bool {
    matches!(content_type, "image/gif" | "image/webp")
}

/// `file`'s shape upright: its preview's (made from the turned picture),
/// else its own; a square when neither is known.
fn shape(file: &MediaFile) -> (u32, u32) {
    match &file.preview {
        Some(p) if p.width > 0 && p.height > 0 => (p.width, p.height),
        _ if file.width > 0 && file.height > 0 => (file.width, file.height),
        _ => (1, 1),
    }
}

/// Where the picture for `file` (of `kind`) comes from, if any.
fn picture(
    file: &MediaFile,
    kind: AttachmentKind,
    stores: Stores<'_>,
) -> Option<AttachmentPicture> {
    let content_type = file.content_type.to_ascii_lowercase();
    let (width, height) = shape(file);
    let picture = |from: PictureFrom, animated| AttachmentPicture {
        ready: match &from {
            PictureFrom::Local(_) => true,
            PictureFrom::Server { file, .. } => stores.downloads.known(*file),
        },
        from,
        width,
        height,
        animated,
        blurhash: file.blurhash.clone(),
    };
    let preview = file.preview.as_ref().map(|p| PictureFrom::Server {
        file: p.id,
        max: limits::PREVIEW_SIZE_MAX,
    });
    let whole = PictureFrom::Server {
        file: file.id,
        max: file.size_bytes,
    };
    match kind {
        AttachmentKind::Image => {
            if let Some(sent) = stores.uploads.sent_file(file.id)
                && decodable(&content_type)
            {
                let from = PictureFrom::Local(sent.source.clone());
                return Some(picture(from, may_move(&content_type)));
            }
            let small = file.size_bytes <= WHOLE_MAX;
            if may_move(&content_type) && small {
                return Some(picture(whole, true));
            }
            if let Some(preview) = preview {
                return Some(picture(preview, false));
            }
            (decodable(&content_type) && small).then(|| picture(whole, false))
        }
        AttachmentKind::Video => preview.map(|p| picture(p, false)),
        AttachmentKind::Audio | AttachmentKind::File => None,
    }
}

/// How `file`'s download stands.
fn save(file: &MediaFile, name: &str, saves: &FileSaves) -> SaveView {
    let Some(s) = saves.get(file.id) else {
        return SaveView::None;
    };
    let total = file.size_bytes.max(s.size_bytes);
    let saving = |got: u64| SaveView::Saving {
        permille: permille(got, total),
        detail: words::progress(got, total),
        label: words::downloading(name),
    };
    match &s.state {
        SaveState::Waiting => saving(0),
        SaveState::Saving { got } => saving(*got),
        SaveState::Saved { path } => SaveView::Saved { path: path.clone() },
        SaveState::Failed(why) => SaveView::Failed {
            why: match why {
                SaveFailure::Unavailable => words::UNAVAILABLE,
                SaveFailure::Unreachable => words::UNREACHABLE,
                SaveFailure::Unwritable => words::UNWRITABLE,
            }
            .to_owned(),
            retry: *why != SaveFailure::Unavailable,
        },
    }
}

/// Thousandths of `got` out of `total` (a file of 0 bytes is done).
fn permille(got: u64, total: u64) -> u16 {
    if total == 0 {
        return 1000;
    }
    let p = u128::from(got.min(total)) * 1000 / u128::from(total);
    u16::try_from(p).unwrap_or(1000)
}

/// `file` as its row shows it.
fn view(file: &MediaFile, stores: Stores<'_>) -> AttachmentView {
    let kind = kind_of(file);
    let name = if file.filename.trim().is_empty() {
        words::NAMELESS.to_owned()
    } else {
        file.filename.clone()
    };
    let details = words::details(&file.filename, file.size_bytes, file.duration_ms);
    let save = save(file, &name, stores.saves);
    let mut a11y_label = format!("{}, {name}, {details}", words::kind_spoken(kind));
    match &save {
        SaveView::None => {}
        SaveView::Saving { detail, .. } => {
            a11y_label.push_str(", downloading, ");
            a11y_label.push_str(detail);
        }
        SaveView::Saved { .. } => {
            a11y_label.push_str(", ");
            a11y_label.push_str(&words::SAVED.to_lowercase());
        }
        SaveView::Failed { why, .. } => {
            a11y_label.push_str(", ");
            a11y_label.push_str(why.trim_end_matches('.'));
        }
    }
    AttachmentView {
        file: file.id,
        kind,
        picture: picture(file, kind, stores),
        download_label: words::download(&name),
        open_label: words::open(&name),
        playback_soon: match kind {
            AttachmentKind::Video => Some(words::VIDEO_SOON),
            AttachmentKind::Audio => Some(words::AUDIO_SOON),
            AttachmentKind::Image | AttachmentKind::File => None,
        },
        filename: file.filename.clone(),
        size_bytes: file.size_bytes,
        details,
        save,
        name,
        a11y_label,
    }
}

#[cfg(test)]
mod tests;
