//! The words of a message's files (docs/04 §9.6 "Attachments"), one place
//! each.

use std::fmt::Write as _;

use kizuna_client_store::SaveFailure;

use crate::composer::words as files;

/// A file whose name can't be opened just now.
pub const NAMELESS: &str = "Attachment";
/// Failed: the person may not read it now, or it is gone.
pub const UNAVAILABLE: &str = "This file isn't available.";
/// Failed: the server wasn't reached, or the download broke off.
pub const UNREACHABLE: &str = "Couldn't download.";
/// Failed: it couldn't be written on this device.
pub const UNWRITABLE: &str = "Couldn't save it to Downloads.";
/// A preview failed: the server wasn't reached, or the download broke off.
pub const PREVIEW_UNREACHABLE: &str = "Couldn't get a preview.";
/// A preview failed: there was no room for it on this device.
pub const PREVIEW_UNWRITABLE: &str = "No room for a preview on this computer.";
/// Failed's action.
pub const TRY_AGAIN: &str = "Try again";
/// Playing a video in place: the server can't stream one yet (owner D4).
pub const VIDEO_SOON: &str = "Playing videos in the app is coming soon.";
/// Playing audio in place: the server can't stream it yet (owner D4).
pub const AUDIO_SOON: &str = "Playing audio in the app is coming soon.";
/// The play button's name.
pub const PLAY: &str = "Play";
/// Shows the saved file in the system's file manager.
pub const REVEAL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else {
    "Show in folder"
};

/// The download button's name: "Download report.pdf".
#[must_use]
pub fn download(name: &str) -> String {
    format!("Download {name}")
}

/// The preview button's name: "Preview report.pdf".
#[must_use]
pub fn preview(name: &str) -> String {
    format!("Preview {name}")
}

/// The bar's name while a preview's file comes: "Getting a preview of report.pdf".
#[must_use]
pub fn previewing(name: &str) -> String {
    format!("Getting a preview of {name}")
}

/// The button that stops a preview's file coming: "Stop getting a preview of report.pdf".
#[must_use]
pub fn stop_preview(name: &str) -> String {
    format!("Stop getting a preview of {name}")
}

/// What screen readers hear when a preview's file came after the person moved on (it is kept,
/// and nothing opened): "report.pdf is ready to preview."
#[must_use]
pub fn preview_ready(name: &str) -> String {
    format!("{name} is ready to preview.")
}

/// Why a preview's file didn't come.
#[must_use]
pub const fn preview_failed(why: SaveFailure) -> &'static str {
    match why {
        SaveFailure::Unavailable => UNAVAILABLE,
        SaveFailure::Unreachable => PREVIEW_UNREACHABLE,
        SaveFailure::Unwritable => PREVIEW_UNWRITABLE,
    }
}

/// What screen readers hear when a preview fails: "No preview of report.pdf. Couldn't get a
/// preview."
#[must_use]
pub fn preview_failed_spoken(name: &str, why: &str) -> String {
    format!("No preview of {name}. {why}")
}

/// Saved: where it went, by its folder's name: "Saved to Downloads".
#[must_use]
pub fn saved(folder: &str) -> String {
    format!("Saved to {folder}")
}

/// The open button's name for a kind that could run something: it shows
/// the file in its folder instead, "Show setup.dmg in Finder".
#[must_use]
pub fn reveal_named(name: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("Show {name} in Finder")
    } else {
        format!("Show {name} in its folder")
    }
}

/// What screen readers hear for an image (v1's words): "Image
/// beach.jpg, 1200 by 800".
#[must_use]
pub fn image_spoken(name: &str, width: u32, height: u32) -> String {
    format!("Image {name}, {width} by {height}")
}

/// What screen readers hear for another file (v1's words): "File
/// report.pdf, PDF · 2.4 MB".
#[must_use]
pub fn file_spoken(kind: super::AttachmentKind, name: &str, details: &str) -> String {
    format!("{} {name}, {details}", kind_spoken(kind))
}

/// The open button's name, once saved: "Open report.pdf".
#[must_use]
pub fn open(name: &str) -> String {
    format!("Open {name}")
}

/// The button that stops a download: "Stop downloading report.pdf".
#[must_use]
pub fn stop(name: &str) -> String {
    format!("Stop downloading {name}")
}

/// The progress bar's name: "Downloading report.pdf".
#[must_use]
pub fn downloading(name: &str) -> String {
    format!("Downloading {name}")
}

/// How far a download is: "1.2 of 4.8 MB".
#[must_use]
pub fn progress(got: u64, total: u64) -> String {
    files::progress(got, total)
}

/// A length as a player shows it: "0:42", "12:05", "1:02:03".
#[must_use]
pub fn duration(ms: u32) -> String {
    let all = ms / 1000;
    let (h, m, s) = (all / 3600, all / 60 % 60, all % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A file's details under its name: "PDF · 2.4 MB", with a video's or
/// audio's length, "MP4 · 12.4 MB · 1:23".
#[must_use]
pub fn details(name: &str, bytes: u64, duration_ms: u32) -> String {
    let mut out = files::ready(name, bytes);
    if duration_ms > 0 {
        let _ = write!(out, " · {}", duration(duration_ms));
    }
    out
}

/// What a file is, said first: "Image", "Video", "Audio", "File".
#[must_use]
pub const fn kind_spoken(kind: super::AttachmentKind) -> &'static str {
    match kind {
        super::AttachmentKind::Image => "Image",
        super::AttachmentKind::Video => "Video",
        super::AttachmentKind::Audio => "Audio",
        super::AttachmentKind::File => "File",
    }
}

/// How many files a message has, as its row's label says it: "1 image",
/// "2 images, 1 file".
#[must_use]
pub fn count_spoken(images: usize, others: usize) -> String {
    let part = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    [
        part(images, "image", "images"),
        part(others, "file", "files"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}
