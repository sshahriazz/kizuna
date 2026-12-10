//! The checks the server makes before it begins a file, a preview or a
//! picture, or gives download links (`apps/kizuna/src/workspaces/files.rs`,
//! `previews.rs`, `pictures.rs`, `downloads.rs`), in its order and its
//! words, so the app refuses at once what would be refused. Who may do
//! what (posting in the channel, managing the workspace, whose file it
//! is) stays the server's to say.

use kizuna_contract_media as wire;

use super::{AttachmentId, PictureFor, PictureSpec, PreviewDraft, PreviewSpec};

/// `filename` as the server will keep it, for a file of `size_bytes`
/// (`media.begin_upload`'s checks, after the channel's id): the name's
/// rules, then the size.
///
/// # Errors
/// [`wire::BAD_FILENAME`], then [`wire::TOO_LARGE`].
pub fn upload_name(filename: &str, size_bytes: u64) -> Result<String, &'static str> {
    let name = wire::filename(filename)?;
    if size_bytes > wire::SIZE_MAX {
        return Err(wire::TOO_LARGE);
    }
    Ok(name)
}

impl PreviewSpec {
    /// Checked as `media.begin_preview` checks it before looking at the
    /// file ([`PreviewDraft::check`]).
    ///
    /// # Errors
    /// [`wire::BAD_PREVIEW`].
    pub fn check(&self) -> Result<(), &'static str> {
        self.draft.check()
    }
}

impl PreviewDraft {
    /// The preview of `file`.
    #[must_use]
    pub fn of(self, file: AttachmentId) -> PreviewSpec {
        PreviewSpec { file, draft: self }
    }

    /// Checked as `media.begin_preview` checks it before looking at the
    /// file: the size, the length, the BlurHash, then the pixels.
    ///
    /// # Errors
    /// [`wire::BAD_PREVIEW`].
    pub fn check(&self) -> Result<(), &'static str> {
        let bad = Err(wire::BAD_PREVIEW);
        if self.size_bytes == 0 || self.size_bytes > wire::PREVIEW_SIZE_MAX {
            return bad;
        }
        if self.duration_ms > wire::DURATION_MAX_MS {
            return bad;
        }
        if !self.blurhash.is_empty() && !wire::blurhash_ok(&self.blurhash) {
            return bad;
        }
        match (self.width, self.height) {
            (0, 0) => Ok(()),
            (w, h) if w > 0 && h > 0 => Ok(()),
            _ => bad,
        }
    }
}

/// Whether a file of `content_type` (as sniffed) may have a preview: an
/// image or a video. The server says the rest (whose, ready, unsent).
#[must_use]
pub fn may_preview(content_type: &str) -> bool {
    content_type.starts_with("image/") || content_type.starts_with("video/")
}

impl PictureSpec {
    /// Checked as `media.begin_picture` checks it first: its size. Whether
    /// the person may change the icon is the server's to say.
    ///
    /// # Errors
    /// [`wire::BAD_PICTURE`].
    pub fn check(&self) -> Result<(), &'static str> {
        if self.size_bytes == 0 || self.size_bytes > wire::PICTURE_SIZE_MAX {
            return Err(wire::BAD_PICTURE);
        }
        Ok(())
    }

    /// The workspace whose icon it is, if it is one.
    #[must_use]
    pub fn workspace(&self) -> Option<crate::backend::WorkspaceId> {
        match self.of {
            PictureFor::Avatar => None,
            PictureFor::Icon(w) => Some(w),
        }
    }
}

/// `files` to ask download links for, each once and in their order: the
/// server refuses a repeated id, and more than [`wire::DOWNLOADS_MAX`].
///
/// # Errors
/// [`wire::TOO_MANY_DOWNLOADS`].
pub fn downloads(files: &[AttachmentId]) -> Result<Vec<AttachmentId>, &'static str> {
    let mut seen = std::collections::HashSet::with_capacity(files.len());
    let once: Vec<AttachmentId> = files.iter().copied().filter(|f| seen.insert(*f)).collect();
    if once.len() > wire::DOWNLOADS_MAX {
        return Err(wire::TOO_MANY_DOWNLOADS);
    }
    Ok(once)
}
