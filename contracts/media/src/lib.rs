//! Contract for attachments (slice 11.1; docs/02 §9.13): the protobuf
//! payloads of the media commands, the upload and download endpoints, and
//! the limits, from `proto/kizuna/media/v1/media.proto` (the op tables are
//! there).

/// Generated from `proto/kizuna/media/v1/media.proto`.
#[allow(clippy::all, missing_docs)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/kizuna.media.v1.rs"));
}

pub use generated::{
    Attachment, AttachmentPreview, AttachmentState, AuthorizeDownloads, BeginPicture, BeginPreview,
    BeginUpload, CancelUpload, ChannelFile, ChannelFiles, DownloadLink, DownloadLinks,
    FetchChannelFiles, FileKind, PictureKind, UploadBegun,
};
pub use prost::Message;
use serde::{Deserialize, Serialize};

/// `Command.type`: [`BeginUpload`] → [`UploadBegun`].
pub const BEGIN_UPLOAD: &str = "media.begin_upload";
/// `Command.type`: [`CancelUpload`] → [`Attachment`].
pub const CANCEL_UPLOAD: &str = "media.cancel_upload";
/// `Command.type`: [`AuthorizeDownloads`] → [`DownloadLinks`].
pub const AUTHORIZE_DOWNLOADS: &str = "media.authorize_downloads";
/// `Command.type`: [`BeginPreview`] → [`UploadBegun`] (11.2).
pub const BEGIN_PREVIEW: &str = "media.begin_preview";
/// `Command.type`: [`FetchChannelFiles`] → [`ChannelFiles`] (11.4).
pub const FETCH_CHANNEL_FILES: &str = "media.fetch_channel_files";
/// [`ChannelFiles`] as the reply's `Any`.
pub const CHANNEL_FILES_TYPE: &str = "type.googleapis.com/kizuna.media.v1.ChannelFiles";
/// The most files in a page of a channel's files (11.4).
pub const FILES_PAGE_MAX: u32 = 50;
/// `Command.type`: [`BeginPicture`] → [`UploadBegun`] (11.5).
pub const BEGIN_PICTURE: &str = "media.begin_picture";
/// What a picture may be (11.5): its sniffed types, as a preview's.
pub const PICTURE_TYPES: [&str; 3] = PREVIEW_TYPES;
/// A picture's most bytes.
pub const PICTURE_SIZE_MAX: u64 = 512 * 1024;
/// A picture's longest side, in pixels.
pub const PICTURE_SIDE_MAX: u32 = 512;
/// A picture's side at least, in pixels.
pub const PICTURE_SIDE_MIN: u32 = 32;
/// Not the caller's to begin: a workspace they can't manage, or no kind
/// (11.5).
pub const CANNOT_PICTURE: &str = "You can't change this picture.";
/// The uploaded picture isn't a small square PNG, JPEG or WebP (11.5).
pub const BAD_PICTURE: &str =
    "Pictures must be square PNG, JPEG or WebP images, 32 to 512 pixels, up to 512 KB.";
/// [`UploadBegun`] as the reply's `Any`.
pub const UPLOAD_BEGUN_TYPE: &str = "type.googleapis.com/kizuna.media.v1.UploadBegun";
/// [`Attachment`] as the reply's `Any`.
pub const ATTACHMENT_TYPE: &str = "type.googleapis.com/kizuna.media.v1.Attachment";
/// [`DownloadLinks`] as the reply's `Any`.
pub const DOWNLOAD_LINKS_TYPE: &str = "type.googleapis.com/kizuna.media.v1.DownloadLinks";

/// `POST`: an upload's bytes (`{id}`: the attachment, hex with dashes).
pub const UPLOAD_PATH: &str = "/v1/media/uploads/{id}";
/// `GET`: a file (`?token=`).
pub const DOWNLOAD_PATH: &str = "/v1/media/files/{id}";
/// The answer to a good upload: [`Attachment`], protobuf.
pub const PROTOBUF: &str = "application/x-protobuf";

/// The largest file (100 MiB).
pub const SIZE_MAX: u64 = 100 * 1024 * 1024;
/// The longest filename, in characters.
pub const FILENAME_MAX: usize = 255;
/// The most attachments on one message.
pub const ATTACHMENTS_MAX: usize = 10;
/// The most attachments one [`AuthorizeDownloads`] names.
pub const DOWNLOADS_MAX: usize = 100;
/// How long an upload token is good (ms).
pub const UPLOAD_TOKEN_MS: i64 = 15 * 60 * 1000;
/// How long a download link is good (ms).
pub const DOWNLOAD_TOKEN_MS: i64 = 10 * 60 * 1000;

/// A preview's types (11.2), as sniffed from its bytes.
pub const PREVIEW_TYPES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
/// The largest preview (256 KiB).
pub const PREVIEW_SIZE_MAX: u64 = 256 * 1024;
/// A preview's longest side, in pixels.
pub const PREVIEW_SIDE_MAX: u32 = 640;
/// A preview's longer side at least (or the original's, if smaller).
pub const PREVIEW_SIDE_MIN: u32 = 32;
/// The longest duration a file says it has (24 hours).
pub const DURATION_MAX_MS: u32 = 24 * 60 * 60 * 1000;
/// The longest BlurHash (9 × 9 components).
pub const BLURHASH_MAX: usize = 4 + 2 * 9 * 9;

/// Not the caller's file, not ready, sent already, not an image or a
/// video, or it has a preview.
pub const CANNOT_PREVIEW: &str = "This file can't have a preview.";
/// A preview that isn't one (see the proto: type, size, shape), or a bad
/// BlurHash, duration or size.
pub const BAD_PREVIEW: &str = "This preview doesn't fit its file.";

/// Without post in the channel (or no such channel).
pub const CANNOT_ATTACH: &str = "You can't add files in this channel.";
/// Past [`SIZE_MAX`], or an upload longer than it said.
pub const TOO_LARGE: &str = "Files can be up to 100 MB.";
/// No filename, or past [`FILENAME_MAX`].
pub const BAD_FILENAME: &str = "Give the file a name of up to 255 characters.";
/// A program (an executable or a script).
pub const NOT_ALLOWED: &str = "Programs can't be shared here.";
/// The upload ended before its size.
pub const INCOMPLETE: &str = "The upload didn't finish. Try again.";
/// A token that is wrong, used or out of date; or the attachment isn't
/// waiting for its bytes.
pub const UPLOAD_EXPIRED: &str = "This upload has expired. Add the file again.";
/// Uploads are off (no storage configured) or storage is down.
pub const CANT_UPLOAD_NOW: &str = "Files can't be uploaded right now. Try again shortly.";
/// Not the person's, or already sent.
pub const CANT_CANCEL: &str = "This upload can't be cancelled.";
/// An attachment on a send that isn't ready, isn't the sender's, is in
/// another channel or was sent already.
pub const NOT_READY: &str = "A file isn't ready to send yet.";
/// More than [`ATTACHMENTS_MAX`] on one message.
pub const TOO_MANY_ATTACHMENTS: &str = "Up to 10 files per message.";
/// More than [`DOWNLOADS_MAX`] at once.
pub const TOO_MANY_DOWNLOADS: &str = "Too many files at once.";

/// Content types shown in place (images, video, audio); everything else
/// is downloaded as a file (`application/octet-stream`, `attachment`).
pub const INLINE: [&str; 11] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/heic",
    "video/mp4",
    "video/quicktime",
    "video/webm",
    "audio/mpeg",
    "audio/ogg",
];

/// Why an upload or download failed (the JSON body of an error status).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaError {
    pub code: MediaErrorCode,
    /// Safe to show.
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaErrorCode {
    /// 401: the token is wrong, used or out of date.
    Expired,
    /// 413: past the size.
    TooLarge,
    /// 415: a program.
    NotAllowed,
    /// 400: ended before its size.
    Incomplete,
    /// 404: no such file, or not the person's to see.
    NotFound,
    /// 429: too many at once.
    Busy,
    /// 503: storage is down or not set up.
    Unavailable,
}

/// The BlurHash alphabet (base 83).
const BASE83: &[u8] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";

/// Whether `hash` is a well-formed BlurHash: base-83 characters, and as
/// long as its first one says (4 + 2 × x × y for x, y components, 1 to 9
/// each). Nothing is decoded.
#[must_use]
pub fn blurhash_ok(hash: &str) -> bool {
    let b = hash.as_bytes();
    if b.len() < 6 || b.len() > BLURHASH_MAX || !b.iter().all(|c| BASE83.contains(c)) {
        return false;
    }
    let Some(size) = BASE83.iter().position(|c| *c == b[0]) else {
        return false;
    };
    let (x, y) = (size % 9 + 1, size / 9 + 1);
    y <= 9 && b.len() == 4 + 2 * x * y
}

/// `path` (an endpoint template) for attachment `id` (hex with dashes).
#[must_use]
pub fn path_for(path: &str, id: &str) -> String {
    path.replace("{id}", id)
}

/// `name` as stored and shown: trimmed, no path or control characters
/// (`/`, `\` and controls become `_`), 1 to [`FILENAME_MAX`] characters.
///
/// # Errors
/// [`BAD_FILENAME`].
pub fn filename(name: &str) -> Result<String, &'static str> {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let n = clean.chars().count();
    if n == 0 || n > FILENAME_MAX || clean == "." || clean == ".." {
        return Err(BAD_FILENAME);
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filenames_lose_paths_and_controls() {
        assert_eq!(filename("  deck.pdf "), Ok("deck.pdf".to_owned()));
        assert_eq!(
            filename("../../etc/passwd"),
            Ok(".._.._etc_passwd".to_owned())
        );
        assert_eq!(filename("a\u{0}b\nc"), Ok("a_b_c".to_owned()));
        for bad in ["", "   ", ".", "..", &"x".repeat(256)] {
            assert_eq!(filename(bad), Err(BAD_FILENAME), "{bad:?}");
        }
    }

    #[test]
    fn blurhashes_are_checked_by_shape() {
        // From blurha.sh: 4 × 3 components.
        assert!(blurhash_ok("LEHV6nWB2yk8pyo0adR*.7kCMdnj"));
        assert!(blurhash_ok("00TI:j"));
        for bad in [
            "",
            "LEHV6nWB2yk8pyo0adR*.7kCMdn",
            "LEHV6nWB2yk8pyo0adR*.7kCMdnj0",
            "LEHV6nWB2yk8pyo0adR*.7kCMd\\j",
            "LEHV6nWB2yk8pyo0adR*.7kCMd\"j",
        ] {
            assert!(!blurhash_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn errors_are_snake_case_json_and_paths_fill_in() {
        let e = MediaError {
            code: MediaErrorCode::TooLarge,
            message: TOO_LARGE.to_owned(),
        };
        assert!(serde_json::to_string(&e).unwrap().contains("\"too_large\""));
        assert_eq!(path_for(DOWNLOAD_PATH, "abc"), "/v1/media/files/abc");
    }
}
