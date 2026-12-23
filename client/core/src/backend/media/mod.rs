//! Media (C24; slices 11.1 to 11.5): files attached to messages, their
//! previews, profile pictures and workspace icons, as the app keeps them.
//! The contract owns each rule and each word ([`limits`]); the checks the
//! server makes before it begins anything are mirrored in `checks`, in
//! its order; the upload and download endpoints' paths and failures are
//! `transfer`. A file's bytes never pass through here: the host streams
//! them (`kizuna-client-host-native`'s `media`), from disk to the upload
//! endpoint and from the download endpoint to wherever they are shown.

mod checks;
mod transfer;

pub use self::checks::{downloads, may_preview, upload_name};
pub use self::transfer::{
    LINK_MARGIN_MS, MediaError, MediaErrorCode, Next, TICKET_MARGIN_MS, TransferFailure,
    download_path, upload_path,
};
use super::{ChannelId, Id, MessageId, PersonId, WorkspaceId};

/// Limits and the server's words for media, for forms and the host to
/// check before sending and to show what the server would.
pub mod limits {
    pub use kizuna_contract_media::{
        ATTACHMENTS_MAX, BAD_FILENAME, BAD_PICTURE, BAD_PREVIEW, BLURHASH_MAX, CANNOT_ATTACH,
        CANNOT_PICTURE, CANNOT_PREVIEW, CANT_CANCEL, CANT_UPLOAD_NOW, DOWNLOAD_TOKEN_MS,
        DOWNLOADS_MAX, DURATION_MAX_MS, FILENAME_MAX, FILES_PAGE_MAX, INCOMPLETE, INLINE,
        NOT_ALLOWED, NOT_READY, PICTURE_SIDE_MAX, PICTURE_SIDE_MIN, PICTURE_SIZE_MAX,
        PICTURE_TYPES, PREVIEW_SIDE_MAX, PREVIEW_SIDE_MIN, PREVIEW_SIZE_MAX, PREVIEW_TYPES,
        SIZE_MAX, TOO_LARGE, TOO_MANY_ATTACHMENTS, TOO_MANY_DOWNLOADS, UPLOAD_EXPIRED,
        UPLOAD_TOKEN_MS, blurhash_ok, filename,
    };
}

/// A file's id on the server (an attachment, its preview, or a picture).
pub type AttachmentId = Id<MediaFile>;

/// A file on the server (the catalog's `Attachment`), as its uploader and
/// readers see it: what begin and the upload say, and a channel's files.
/// Its bytes are read with a download link ([`DownloadLink`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFile {
    pub id: AttachmentId,
    /// The channel it was begun in; `None` for a picture.
    pub channel: Option<ChannelId>,
    pub state: FileState,
    /// As stored and shown (the contract's `filename` rules).
    pub filename: String,
    /// As sniffed from its bytes; empty until they are in.
    pub content_type: String,
    pub size_bytes: u64,
    /// In pixels, from its header (or what the sender said, for a
    /// video); 0: not known.
    pub width: u32,
    pub height: u32,
    /// What the sender said (audio, video); 0: none.
    pub duration_ms: u32,
    /// A blurred stand-in while it loads (a BlurHash); empty: none.
    pub blurhash: String,
    /// The small image shown in place of it (11.2), once uploaded.
    pub preview: Option<FilePreview>,
    /// A preview's own file: the file it previews.
    pub preview_of: Option<AttachmentId>,
    /// A profile picture or a workspace icon (11.5); `None`: a file.
    pub picture: Option<PictureKind>,
}

/// Where a file is (the contract's `AttachmentState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// Begun: its bytes aren't in yet.
    Uploading,
    /// Its bytes are in and checked: it can be sent and read.
    Ready,
    /// A scanner found something: never served.
    Quarantined,
    /// Its upload broke off or didn't pass: begin again.
    Failed,
    /// Cancelled, or a picture replaced.
    Deleted,
}

/// A file's preview (11.2): its own file, read like any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePreview {
    pub id: AttachmentId,
    /// One of [`limits::PREVIEW_TYPES`].
    pub content_type: String,
    pub width: u32,
    pub height: u32,
}

/// What a picture is for (11.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    /// A profile picture (`identity.update_profile`'s `avatar_id`).
    Avatar,
    /// A workspace icon (`directory.update_workspace`'s `icon_id`).
    Icon,
}

/// A page of a channel's files is filtered by this (by the sniffed type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum FileKind {
    #[default]
    Any,
    Images,
    Videos,
    Audio,
    /// Neither an image, a video nor audio.
    Other,
}

impl FileKind {
    /// Whether a file sniffed as `content_type` is of this kind (as the
    /// server filters).
    #[must_use]
    pub fn takes(self, content_type: &str) -> bool {
        let is = |family: &str| content_type.starts_with(family);
        match self {
            Self::Any => true,
            Self::Images => is("image/"),
            Self::Videos => is("video/"),
            Self::Audio => is("audio/"),
            Self::Other => !is("image/") && !is("video/") && !is("audio/"),
        }
    }
}

/// Where to send a file's bytes, and the one-time token to send them with
/// (`media.begin_upload`, `begin_preview` or `begin_picture`). Its `Debug`
/// hides the token.
#[derive(Clone, PartialEq, Eq)]
pub struct UploadTicket {
    /// The file begun (`uploading`).
    pub file: AttachmentId,
    /// The upload endpoint's path for it ([`upload_path`]).
    pub path: String,
    /// `Authorization: Bearer` for that one upload: spent once the server
    /// starts taking the bytes, whatever happens after.
    pub token: String,
    /// When the token stops working (Unix ms; [`limits::UPLOAD_TOKEN_MS`]
    /// after begin).
    pub expires_at_ms: i64,
}

impl std::fmt::Debug for UploadTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadTicket")
            .field("file", &self.file)
            .field("path", &self.path)
            .field("expires_at_ms", &self.expires_at_ms)
            .finish_non_exhaustive()
    }
}

/// Where to read one file now (`media.authorize_downloads`): the download
/// endpoint's path with its token in the query. Its `Debug` hides the
/// token.
#[derive(Clone, PartialEq, Eq)]
pub struct DownloadLink {
    pub file: AttachmentId,
    /// [`download_path`] and `?token=`: append it to the server's address.
    pub path: String,
    /// When it stops working (Unix ms; [`limits::DOWNLOAD_TOKEN_MS`] after
    /// it was given).
    pub expires_at_ms: i64,
}

impl std::fmt::Debug for DownloadLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DownloadLink")
            .field("file", &self.file)
            .field("expires_at_ms", &self.expires_at_ms)
            .finish_non_exhaustive()
    }
}

/// The links given, and the files asked for that the person may not read
/// now (or that aren't ready).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DownloadLinks {
    pub links: Vec<DownloadLink>,
    pub refused: Vec<AttachmentId>,
}

/// Which page of a channel's files to fetch (`media.fetch_channel_files`,
/// 11.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelFilesQuery {
    pub channel: ChannelId,
    /// The page after this file (the last page's
    /// [`ChannelFilesPage::next_before`]); `None`: the newest.
    pub before: Option<AttachmentId>,
    pub kind: FileKind,
    /// 0 or at most [`limits::FILES_PAGE_MAX`] (0: that many).
    pub limit: u32,
}

impl ChannelFilesQuery {
    /// `channel`'s newest page of `kind`, as full as a page goes.
    #[must_use]
    pub fn first(channel: ChannelId, kind: FileKind) -> Self {
        Self {
            channel,
            before: None,
            kind,
            limit: 0,
        }
    }
}

/// A file sent in a channel, with where it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelFile {
    pub file: MediaFile,
    /// The message it was sent with.
    pub message: MessageId,
    /// Who sent it.
    pub author: PersonId,
    /// When (Unix ms).
    pub sent_at_ms: i64,
}

/// A page of a channel's files, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChannelFilesPage {
    pub files: Vec<ChannelFile>,
    /// Where the next page starts; `None`: this was the last.
    pub next_before: Option<AttachmentId>,
}

/// A preview of one of the person's files (`media.begin_preview`, 11.2):
/// which file, and what the preview made on their device says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSpec {
    /// The file it previews: the person's, ready, not sent yet, an image
    /// or a video ([`may_preview`]), without a preview.
    pub file: AttachmentId,
    pub draft: PreviewDraft,
}

/// A preview made on the person's device (11.2), before the file it
/// previews is known by its id: begun with this, then uploaded like a
/// file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewDraft {
    /// The preview's bytes: 1 to [`limits::PREVIEW_SIZE_MAX`].
    pub size_bytes: u64,
    /// The original's size in pixels when its header has none (a video):
    /// both or neither (0, 0).
    pub width: u32,
    pub height: u32,
    /// The original's length (audio, video); 0: none.
    pub duration_ms: u32,
    /// A BlurHash of it ([`limits::blurhash_ok`]); empty: none.
    pub blurhash: String,
}

/// Whose picture a new one is (11.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureFor {
    /// The person's profile picture.
    Avatar,
    /// This workspace's icon (its managers).
    Icon(WorkspaceId),
}

/// A picture to upload (`media.begin_picture`): a square PNG, JPEG or
/// WebP of [`limits::PICTURE_SIDE_MIN`] to [`limits::PICTURE_SIDE_MAX`]
/// pixels, made on the person's device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PictureSpec {
    pub of: PictureFor,
    /// 1 to [`limits::PICTURE_SIZE_MAX`] bytes.
    pub size_bytes: u64,
}

impl super::ProfilePatch {
    /// The profile picture: `file`, a picture the person uploaded, or none
    /// (`identity.update_profile`'s `avatar_id` and `clear_avatar`, 11.5).
    #[must_use]
    pub fn picture(file: Option<AttachmentId>) -> Self {
        Self(kizuna_contract_identity::profiles::UpdateProfile {
            avatar_id: file.map(Id::to_wire).unwrap_or_default(),
            clear_avatar: file.is_none(),
            ..Default::default()
        })
    }
}

impl super::WorkspaceChange {
    /// `workspace`'s icon: `file`, a picture its manager uploaded, or none
    /// (`directory.update_workspace`'s `icon_id` and `clear_icon`, 11.5).
    #[must_use]
    pub fn icon(workspace: WorkspaceId, file: Option<AttachmentId>) -> Self {
        Self {
            icon: Some(file),
            ..Self::of(workspace)
        }
    }
}

#[cfg(test)]
mod tests;
