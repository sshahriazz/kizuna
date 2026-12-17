//! Media (C24): files, previews and pictures begun, cancelled, read and
//! listed as the server does (`apps/kizuna/src/workspaces/files.rs`,
//! `previews.rs`, `pictures.rs`, `downloads.rs`, `channel_files.rs`), in
//! its order and its words. Every file is the mock person's (nobody else
//! uploads here). Their bytes come in and go out through the test hooks
//! in `media_transfer` ([`MockBackend::upload`], [`MockBackend::download`]),
//! as the endpoints take and serve them; they go with a message (`sending`).

use kizuna_contract_media as wire;

use super::MockBackend;
use super::directory::{forbidden, invalid, is_admin};
use super::messaging::new_id;
use crate::backend::media::{
    AttachmentId, ChannelFile, ChannelFilesPage, ChannelFilesQuery, DownloadLink, DownloadLinks,
    FileKind, FileState, MediaFile, PictureFor, PictureKind, PictureSpec, PreviewSpec,
    UploadTicket, download_path, limits, may_preview, upload_path,
};
use crate::backend::{
    ApiError, ChannelId, MediaCommand, MediaReply, MessageId, WorkspaceId, messages,
};
use crate::mock::ME_ID;

// The gateway's word for a request it can't read (a repeated id, a page
// past its size), as drafts say it too.
use crate::backend::messaging::limits::MALFORMED;

/// A file as the mock server keeps it.
#[derive(Debug, Clone)]
pub(super) struct Stored {
    pub(super) file: MediaFile,
    /// An icon's workspace.
    pub(super) workspace: Option<WorkspaceId>,
    /// Its upload token, until spent (the upload began) or the file is
    /// dropped.
    pub(super) token: Option<String>,
    /// When the token stops working (wall ms).
    pub(super) token_until_ms: i64,
    /// Its bytes, once uploaded.
    pub(super) bytes: Option<Vec<u8>>,
    /// The message it was sent with, and when (wall ms).
    pub(super) sent: Option<(MessageId, i64)>,
    /// A picture put on the profile or a workspace.
    pub(super) used: bool,
}

/// A download token and what it reads.
#[derive(Debug, Clone)]
pub(super) struct Grant {
    pub(super) token: String,
    pub(super) files: Vec<AttachmentId>,
    pub(super) until_ms: i64,
}

/// Every file begun, oldest first (a channel's files list newest begun
/// first, as the server's UUIDv7 ids order them), and the download grants
/// still good.
#[derive(Debug, Default)]
pub(super) struct Files {
    pub(super) list: Vec<Stored>,
    pub(super) grants: Vec<Grant>,
}

impl Files {
    pub(super) fn get(&self, id: AttachmentId) -> Option<&Stored> {
        self.list.iter().find(|s| s.file.id == id)
    }

    pub(super) fn get_mut(&mut self, id: AttachmentId) -> Option<&mut Stored> {
        self.list.iter_mut().find(|s| s.file.id == id)
    }
}

/// What a file is begun as.
#[derive(Debug, Clone, Copy)]
enum Making {
    File,
    Preview(AttachmentId),
    Picture(PictureKind, Option<WorkspaceId>),
}

/// 32 random bytes as hex: a token, as the server makes them.
pub(super) fn token(rng: &mut fastrand::Rng) -> String {
    (0..4).map(|_| format!("{:016x}", rng.u64(..))).collect()
}

/// Whether a file of `content_type` is of `kind` (by its major type).
fn of_kind(content_type: &str, kind: FileKind) -> bool {
    let major = content_type.split('/').next().unwrap_or_default();
    match kind {
        FileKind::Any => true,
        FileKind::Images => major == "image",
        FileKind::Videos => major == "video",
        FileKind::Audio => major == "audio",
        FileKind::Other => !matches!(major, "image" | "video" | "audio"),
    }
}

impl MockBackend {
    pub(super) fn serve_media(&mut self, command: &MediaCommand) -> Result<MediaReply, ApiError> {
        match command {
            MediaCommand::BeginUpload {
                channel,
                filename,
                size_bytes,
            } => self.begin_upload(*channel, filename, *size_bytes),
            MediaCommand::BeginPreview(spec) => self.begin_preview(spec),
            MediaCommand::BeginPicture(spec) => self.begin_picture(*spec),
            MediaCommand::CancelUpload { file } => self.cancel_upload(*file),
            MediaCommand::AuthorizeDownloads { files } => self.authorize_downloads(files),
            MediaCommand::FetchChannelFiles(query) => self.channel_files(query),
        }
    }

    /// `media.begin_upload`: its name, its size, then posting in the
    /// channel.
    fn begin_upload(
        &mut self,
        channel: ChannelId,
        filename: &str,
        size_bytes: u64,
    ) -> Result<MediaReply, ApiError> {
        let name = wire::filename(filename).map_err(invalid)?;
        if size_bytes > limits::SIZE_MAX {
            return Err(invalid(limits::TOO_LARGE));
        }
        if !matches!(self.visible(channel), Some((_, _, true))) {
            return Err(forbidden(limits::CANNOT_ATTACH));
        }
        let ticket = self.begin(Some(channel), name, size_bytes, Making::File);
        Ok(MediaReply::UploadBegun(ticket))
    }

    /// `media.begin_preview`: its shape, then the file (the person's,
    /// ready, unsent, an image or a video, without a preview). What it
    /// says of the original is kept on it; a preview of it still
    /// uploading is dropped.
    fn begin_preview(&mut self, spec: &PreviewSpec) -> Result<MediaReply, ApiError> {
        spec.check().map_err(invalid)?;
        let cannot = || forbidden(limits::CANNOT_PREVIEW);
        let original = self
            .media
            .get_mut(spec.file)
            .filter(|s| {
                s.file.state == FileState::Ready
                    && s.sent.is_none()
                    && s.file.preview_of.is_none()
                    && s.file.picture.is_none()
                    && s.file.preview.is_none()
            })
            .ok_or_else(cannot)?;
        if !may_preview(&original.file.content_type) {
            return Err(cannot());
        }
        let sized = original.file.width > 0 && original.file.height > 0;
        let said = &spec.draft;
        let claimed = said.width > 0 && said.height > 0;
        if !sized && !claimed {
            return Err(invalid(limits::BAD_PREVIEW));
        }
        let f = &mut original.file;
        if !sized {
            (f.width, f.height) = (said.width, said.height);
        }
        f.duration_ms = said.duration_ms;
        f.blurhash.clone_from(&said.blurhash);
        let channel = f.channel;
        for p in &mut self.media.list {
            if p.file.preview_of == Some(spec.file) && p.file.state == FileState::Uploading {
                p.file.state = FileState::Deleted;
                p.token = None;
            }
        }
        let ticket = self.begin(
            channel,
            "preview".into(),
            spec.draft.size_bytes,
            Making::Preview(spec.file),
        );
        Ok(MediaReply::UploadBegun(ticket))
    }

    /// `media.begin_picture`: its size, then whose: anyone's own profile
    /// picture, a workspace's icon only for its managers.
    fn begin_picture(&mut self, spec: PictureSpec) -> Result<MediaReply, ApiError> {
        spec.check().map_err(invalid)?;
        let (kind, workspace, name) = match spec.of {
            PictureFor::Avatar => (PictureKind::Avatar, None, "avatar"),
            PictureFor::Icon(w) => {
                if !self.workspaces.iter().any(|x| x.id == w && is_admin(x)) {
                    return Err(forbidden(limits::CANNOT_PICTURE));
                }
                (PictureKind::Icon, Some(w), "icon")
            }
        };
        let ticket = self.begin(
            None,
            name.into(),
            spec.size_bytes,
            Making::Picture(kind, workspace),
        );
        Ok(MediaReply::UploadBegun(ticket))
    }

    /// A new file waiting for its bytes, and where they go.
    fn begin(
        &mut self,
        channel: Option<ChannelId>,
        filename: String,
        size_bytes: u64,
        making: Making,
    ) -> UploadTicket {
        let id: AttachmentId = new_id(&mut self.rng);
        let token = token(&mut self.rng);
        let until = self.now_ms + limits::UPLOAD_TOKEN_MS;
        let (preview_of, picture, workspace) = match making {
            Making::File => (None, None, None),
            Making::Preview(of) => (Some(of), None, None),
            Making::Picture(kind, workspace) => (None, Some(kind), workspace),
        };
        self.media.list.push(Stored {
            file: MediaFile {
                id,
                channel,
                state: FileState::Uploading,
                filename,
                content_type: String::new(),
                size_bytes,
                width: 0,
                height: 0,
                duration_ms: 0,
                blurhash: String::new(),
                preview: None,
                preview_of,
                picture,
            },
            workspace,
            token: Some(token.clone()),
            token_until_ms: until,
            bytes: None,
            sent: None,
            used: false,
        });
        UploadTicket {
            file: id,
            path: upload_path(id),
            token,
            expires_at_ms: until,
        }
    }

    /// `media.cancel_upload`: one of the person's files not sent (nor a
    /// picture in use) is deleted, with its previews.
    fn cancel_upload(&mut self, file: AttachmentId) -> Result<MediaReply, ApiError> {
        let s = self
            .media
            .get_mut(file)
            .filter(|s| s.sent.is_none() && s.file.state != FileState::Deleted && !s.used)
            .ok_or_else(|| forbidden(limits::CANT_CANCEL))?;
        s.file.state = FileState::Deleted;
        s.file.preview = None;
        s.token = None;
        s.bytes = None;
        let gone = s.file.clone();
        for p in &mut self.media.list {
            if p.file.preview_of == Some(file) {
                p.file.state = FileState::Deleted;
                p.token = None;
                p.bytes = None;
            }
        }
        Ok(MediaReply::Cancelled(Box::new(gone)))
    }

    /// Whether the mock person may read file `id` now: ready with its
    /// bytes, and in a conversation they can read (a picture: theirs).
    fn file_readable(&self, id: AttachmentId) -> bool {
        self.media.get(id).is_some_and(|s| {
            s.file.state == FileState::Ready
                && s.bytes.is_some()
                && match s.file.channel {
                    Some(channel) => self.readable(channel).is_some(),
                    None => s.file.picture.is_some(),
                }
        })
    }

    /// `media.authorize_downloads`: each once, at most
    /// [`limits::DOWNLOADS_MAX`]; one token for those the person may read
    /// now, the rest refused.
    fn authorize_downloads(&mut self, files: &[AttachmentId]) -> Result<MediaReply, ApiError> {
        if files.len() > limits::DOWNLOADS_MAX {
            return Err(invalid(limits::TOO_MANY_DOWNLOADS));
        }
        let mut seen = std::collections::HashSet::new();
        if !files.iter().all(|f| seen.insert(*f)) {
            return Err(invalid(MALFORMED));
        }
        let now = self.now_ms;
        self.media.grants.retain(|g| g.until_ms > now);
        let (allowed, refused): (Vec<AttachmentId>, Vec<AttachmentId>) =
            files.iter().partition(|f| self.file_readable(**f));
        if allowed.is_empty() {
            return Ok(MediaReply::DownloadLinks(DownloadLinks {
                links: Vec::new(),
                refused,
            }));
        }
        let token = token(&mut self.rng);
        let until = now + limits::DOWNLOAD_TOKEN_MS;
        let links = allowed
            .iter()
            .map(|f| DownloadLink {
                file: *f,
                path: format!("{}?token={token}", download_path(*f)),
                expires_at_ms: until,
            })
            .collect();
        self.media.grants.push(Grant {
            token,
            files: allowed,
            until_ms: until,
        });
        Ok(MediaReply::DownloadLinks(DownloadLinks { links, refused }))
    }

    /// `media.fetch_channel_files`: a page of a channel's sent files,
    /// newest first, of a kind.
    fn channel_files(&self, query: &ChannelFilesQuery) -> Result<MediaReply, ApiError> {
        let limit = match query.limit {
            0 => limits::FILES_PAGE_MAX,
            n if n <= limits::FILES_PAGE_MAX => n,
            _ => return Err(invalid(MALFORMED)),
        } as usize;
        if self.readable(query.channel).is_none() {
            return Err(forbidden(messages::CANNOT_READ));
        }
        // Before the cursor: begun before it (a cursor nobody has: none).
        let end = match query.before {
            None => self.media.list.len(),
            Some(before) => self
                .media
                .list
                .iter()
                .position(|s| s.file.id == before)
                .unwrap_or(0),
        };
        let mut page: Vec<ChannelFile> = self
            .media
            .list
            .iter()
            .take(end)
            .rev()
            .filter(|s| {
                s.file.channel == Some(query.channel)
                    && s.file.state == FileState::Ready
                    && s.file.preview_of.is_none()
                    && of_kind(&s.file.content_type, query.kind)
            })
            .filter_map(|s| {
                let (message, sent_at_ms) = s.sent?;
                Some(ChannelFile {
                    file: s.file.clone(),
                    message,
                    author: ME_ID,
                    sent_at_ms,
                })
            })
            .take(limit + 1)
            .collect();
        let more = page.len() > limit;
        page.truncate(limit);
        let next_before = page.last().filter(|_| more).map(|f| f.file.id);
        Ok(MediaReply::ChannelFiles(ChannelFilesPage {
            files: page,
            next_before,
        }))
    }
}
