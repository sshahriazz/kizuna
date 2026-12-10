//! Media's commands and replies (C24): beginning files, previews and
//! pictures, cancelling one, download links, and a channel's files. The
//! bytes go up and come down over HTTP, not here (`media::transfer`).

use super::{Command, Reply};
use crate::backend::ChannelId;
use crate::backend::media::{
    AttachmentId, ChannelFilesPage, ChannelFilesQuery, DownloadLinks, MediaFile, PictureSpec,
    PreviewSpec, UploadTicket,
};

/// What the app asks media.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaCommand {
    /// Begin a file of `size_bytes` named `filename` in `channel`, to send
    /// with a message there (`media.begin_upload`; needs post). Check it
    /// with [`upload_name`](crate::backend::media::upload_name) first.
    BeginUpload {
        channel: ChannelId,
        filename: String,
        size_bytes: u64,
    },
    /// Begin a preview of one of the person's files
    /// (`media.begin_preview`, 11.2).
    BeginPreview(PreviewSpec),
    /// Begin a profile picture or a workspace icon
    /// (`media.begin_picture`, 11.5).
    BeginPicture(PictureSpec),
    /// Drop one of the person's files not sent yet
    /// (`media.cancel_upload`).
    CancelUpload { file: AttachmentId },
    /// Links to read these files now (`media.authorize_downloads`): each
    /// once, at most
    /// [`limits::DOWNLOADS_MAX`](crate::backend::media::limits::DOWNLOADS_MAX)
    /// ([`downloads`](crate::backend::media::downloads)).
    AuthorizeDownloads { files: Vec<AttachmentId> },
    /// A page of a channel's files (`media.fetch_channel_files`, 11.4;
    /// needs see).
    FetchChannelFiles(ChannelFilesQuery),
}

/// Media's answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaReply {
    /// Begun ([`MediaCommand::BeginUpload`], `BeginPreview`,
    /// `BeginPicture`): where its bytes go.
    UploadBegun(UploadTicket),
    /// Cancelled ([`MediaCommand::CancelUpload`]): the file as it is now
    /// (deleted).
    Cancelled(Box<MediaFile>),
    /// [`MediaCommand::AuthorizeDownloads`]'s links.
    DownloadLinks(DownloadLinks),
    /// [`MediaCommand::FetchChannelFiles`]'s page.
    ChannelFiles(ChannelFilesPage),
}

impl From<MediaCommand> for Command {
    fn from(command: MediaCommand) -> Self {
        Self::Media(command)
    }
}

impl From<MediaReply> for Reply {
    fn from(reply: MediaReply) -> Self {
        Self::Media(reply)
    }
}
