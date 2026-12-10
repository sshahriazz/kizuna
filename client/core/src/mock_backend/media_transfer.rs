//! The file endpoints as test hooks (C24): an upload's bytes taken with
//! its token, a file read with a download link, files sent with a message
//! (until sends carry files, C22), and pictures put on a profile or a
//! workspace. Checked as the server checks them (`apps/kizuna/src/
//! workspaces/transfer.rs`, `modules/media/src/sniff.rs`, `check.rs`):
//! the token claimed once (anything failing after that fails the file),
//! too long, a program, too short; the type from the bytes; a preview or
//! a picture must fit. Sizes in pixels are read from PNG and GIF headers
//! only (the server reads every image type's): tests' pictures are PNGs.

use super::MockBackend;
use super::media::Stored;
use crate::backend::media::{
    AttachmentId, FilePreview, FileState, MediaError, MediaErrorCode, MediaFile, PictureKind,
    download_path, limits,
};
use crate::backend::{ChannelId, MessageId, MessageKind, WorkspaceId};
use crate::mock::ME_ID;

/// What the download endpoint says of any file it won't serve
/// (`apps/kizuna/src/media_http.rs`, in no contract).
pub(super) const NOT_AVAILABLE: &str = "This file isn't available.";

fn refusal(code: MediaErrorCode, message: &str) -> MediaError {
    MediaError {
        code,
        message: message.to_owned(),
    }
}

/// Programs, by their first bytes (the server's list).
const PROGRAMS: [&[u8]; 10] = [
    b"MZ",
    b"\x7fELF",
    b"\xfe\xed\xfa\xce",
    b"\xfe\xed\xfa\xcf",
    b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"#!",
    b"\0asm",
    b"\xef\xbb\xbf#!",
];

/// Types by their first bytes (the server's, without its media boxes).
const MAGIC: [(&[u8], &str); 14] = [
    (b"\x89PNG\r\n\x1a\n", "image/png"),
    (b"\xff\xd8\xff", "image/jpeg"),
    (b"GIF87a", "image/gif"),
    (b"GIF89a", "image/gif"),
    (b"%PDF-", "application/pdf"),
    (b"\x1a\x45\xdf\xa3", "video/webm"),
    (b"ID3", "audio/mpeg"),
    (b"OggS", "audio/ogg"),
    (b"fLaC", "audio/flac"),
    (b"PK\x03\x04", "application/zip"),
    (b"PK\x05\x06", "application/zip"),
    (b"\x1f\x8b", "application/gzip"),
    (b"7z\xbc\xaf\x27\x1c", "application/x-7z-compressed"),
    (b"Rar!\x1a\x07", "application/vnd.rar"),
];

/// `bytes`' type, or `None` for a program.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let head = bytes.get(..bytes.len().min(512)).unwrap_or_default();
    if PROGRAMS.iter().any(|m| head.starts_with(m)) {
        return None;
    }
    if let Some((_, t)) = MAGIC.iter().find(|(m, _)| head.starts_with(m)) {
        return Some(t);
    }
    if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    // Text: no NULs, UTF-8 (a character cut at the head's end aside).
    let text = match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none() && head.len() == 512,
    };
    if text && !head.contains(&0) {
        return Some("text/plain; charset=utf-8");
    }
    Some("application/octet-stream")
}

/// A PNG's or a GIF's size in pixels, from its header.
fn pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    let be = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let le = |at: usize| {
        Some(u32::from(u16::from_le_bytes(
            bytes.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        return Some((be(16)?, be(20)?));
    }
    if bytes.starts_with(b"GIF8") {
        return Some((le(6)?, le(8)?));
    }
    None
}

/// Whether a preview of `kind` and `size` fits within `side_max` and the
/// shape of `original` (the server's `preview_fits`).
fn fits(kind: &str, size: Option<(u32, u32)>, original: (u32, u32), side_max: u32) -> bool {
    let Some((w, h)) = size else {
        return false;
    };
    let long = w.max(h);
    let floor = limits::PREVIEW_SIDE_MIN
        .min(original.0.max(original.1))
        .max(1);
    if !limits::PREVIEW_TYPES.contains(&kind) || w == 0 || h == 0 || long > side_max || long < floor
    {
        return false;
    }
    let shaped = |(ow, oh): (u32, u32)| {
        let (w, h, ow, oh) = (u64::from(w), u64::from(h), u64::from(ow), u64::from(oh));
        (w * oh).abs_diff(h * ow) <= ow + oh
    };
    shaped(original) || shaped((original.1, original.0))
}

/// Bytes taken as their file: their type, and their size in pixels when
/// it could be read.
type Taken = (&'static str, Option<(u32, u32)>);

impl MockBackend {
    /// Tests (C24): file `file`'s `bytes`, as `POST` to the upload
    /// endpoint with `token` (its ticket's) does: the file as it is now,
    /// or the endpoint's refusal.
    ///
    /// # Errors
    /// `Expired` (no such upload, a wrong, spent or old token), then once
    /// the token is spent (the file fails too): `TooLarge`, `NotAllowed`
    /// (a program, or a preview or picture that doesn't fit),
    /// `Incomplete`.
    pub fn upload(
        &mut self,
        file: AttachmentId,
        token: &str,
        bytes: &[u8],
    ) -> Result<MediaFile, MediaError> {
        let now = self.now_ms;
        let expired = || refusal(MediaErrorCode::Expired, limits::UPLOAD_EXPIRED);
        let s = self
            .media
            .get_mut(file)
            .filter(|s| {
                s.file.state == FileState::Uploading
                    && s.token.as_deref() == Some(token)
                    && s.token_until_ms > now
            })
            .ok_or_else(expired)?;
        // Claimed: the token is spent, whatever happens next.
        s.token = None;
        let (kind, size) = match self.taken(file, bytes) {
            Ok(taken) => taken,
            Err(e) => {
                if let Some(s) = self.media.get_mut(file) {
                    s.file.state = FileState::Failed;
                }
                return Err(e);
            }
        };
        let s = self.media.get_mut(file).ok_or_else(expired)?;
        let f = &mut s.file;
        f.state = FileState::Ready;
        f.content_type = kind.to_owned();
        (f.width, f.height) = size.unwrap_or_default();
        s.bytes = Some(bytes.to_vec());
        let done = s.file.clone();
        if let Some(original) = done.preview_of.and_then(|o| self.media.get_mut(o)) {
            original.file.preview = Some(FilePreview {
                id: done.id,
                content_type: done.content_type.clone(),
                width: done.width,
                height: done.height,
            });
        }
        Ok(done)
    }

    /// Whether `bytes` are what file `id` was begun as: its size, not a
    /// program, and (a preview, a picture) fitting. Their type and size in
    /// pixels.
    fn taken(&self, id: AttachmentId, bytes: &[u8]) -> Result<Taken, MediaError> {
        let incomplete = |code| refusal(code, limits::INCOMPLETE);
        let file = &self
            .media
            .get(id)
            .ok_or_else(|| refusal(MediaErrorCode::Expired, limits::UPLOAD_EXPIRED))?
            .file;
        let got = bytes.len() as u64;
        if got > file.size_bytes {
            return Err(incomplete(MediaErrorCode::TooLarge));
        }
        let kind =
            sniff(bytes).ok_or_else(|| refusal(MediaErrorCode::NotAllowed, limits::NOT_ALLOWED))?;
        if got < file.size_bytes {
            return Err(incomplete(MediaErrorCode::Incomplete));
        }
        let size = pixels(bytes);
        if let Some(original) = file.preview_of {
            let of = self
                .media
                .get(original)
                .map(|o| (o.file.width, o.file.height))
                .filter(|(w, h)| *w > 0 && *h > 0);
            if !of.is_some_and(|of| fits(kind, size, of, limits::PREVIEW_SIDE_MAX)) {
                return Err(refusal(MediaErrorCode::NotAllowed, limits::BAD_PREVIEW));
            }
        } else if file.picture.is_some() {
            let square = (limits::PICTURE_SIDE_MAX, limits::PICTURE_SIDE_MAX);
            if !fits(kind, size, square, limits::PICTURE_SIDE_MAX) {
                return Err(refusal(MediaErrorCode::NotAllowed, limits::BAD_PICTURE));
            }
        }
        Ok((kind, size))
    }

    /// Tests (C24): the bytes a download link's `path` (with its
    /// `?token=`) reads, as `GET` on the download endpoint does.
    ///
    /// # Errors
    /// `NotFound` for anything it won't serve (one answer).
    pub fn download(&self, path: &str) -> Result<Vec<u8>, MediaError> {
        let not_found = || refusal(MediaErrorCode::NotFound, NOT_AVAILABLE);
        let (route, token) = path.split_once("?token=").ok_or_else(not_found)?;
        let id = route
            .rsplit('/')
            .next()
            .and_then(|text| AttachmentId::parse(text).ok())
            .filter(|id| download_path(*id) == route)
            .ok_or_else(not_found)?;
        let granted = self
            .media
            .grants
            .iter()
            .any(|g| g.token == token && g.until_ms > self.now_ms && g.files.contains(&id));
        self.media
            .get(id)
            .filter(|s| granted && s.file.state == FileState::Ready)
            .and_then(|s| s.bytes.clone())
            .ok_or_else(not_found)
    }

    /// Tests (C24): the mock person sends `files` in `channel` with a
    /// message naming them, as a send with attachments will (C22): each
    /// theirs, ready, begun there and not sent, at most
    /// [`limits::ATTACHMENTS_MAX`]. The message's id; `None` if any isn't
    /// (nothing sent).
    pub fn send_files(&mut self, channel: ChannelId, files: &[AttachmentId]) -> Option<MessageId> {
        if !matches!(self.visible(channel), Some((_, _, true)))
            || files.is_empty()
            || files.len() > limits::ATTACHMENTS_MAX
        {
            return None;
        }
        let sendable = |s: &Stored| {
            s.file.channel == Some(channel)
                && s.file.state == FileState::Ready
                && s.sent.is_none()
                && s.file.preview_of.is_none()
        };
        let names: Vec<String> = files
            .iter()
            .map(|f| {
                self.media
                    .get(*f)
                    .filter(|s| sendable(s))
                    .map(|s| s.file.filename.clone())
            })
            .collect::<Option<_>>()?;
        let message = self.write(channel, ME_ID, MessageKind::Text(names.join(", ").into()));
        let sent = Some((message.id, message.created_at_ms));
        for s in &mut self.media.list {
            let previewed = s.file.preview_of.is_some_and(|o| files.contains(&o));
            if files.contains(&s.file.id) || previewed {
                s.sent = sent;
            }
        }
        Some(message.id)
    }

    /// Puts picture `next` of `kind` (an icon: `workspace`'s) in place of
    /// `before`, as the server's `swap_picture_in` does: `next` must be
    /// the person's ready picture of that kind (then it is in use); the one
    /// it replaces is deleted. False, changing nothing, if `next` isn't.
    pub(super) fn swap_picture(
        &mut self,
        (kind, workspace): (PictureKind, Option<WorkspaceId>),
        before: Option<AttachmentId>,
        next: Option<AttachmentId>,
    ) -> bool {
        if let Some(next) = next {
            let Some(s) = self.media.get_mut(next).filter(|s| {
                s.file.picture == Some(kind)
                    && s.file.state == FileState::Ready
                    && s.workspace == workspace
            }) else {
                return false;
            };
            s.used = true;
        }
        if let Some(gone) = before
            .filter(|b| Some(*b) != next)
            .and_then(|b| self.media.get_mut(b))
            .filter(|s| s.file.picture.is_some())
        {
            gone.file.state = FileState::Deleted;
            gone.bytes = None;
        }
        true
    }
}
