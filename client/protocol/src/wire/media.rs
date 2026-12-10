//! Media on the wire (C24; slices 11.1 to 11.5): beginning files,
//! previews and pictures, cancelling one, download links and a channel's
//! files; and the upload endpoint's answer, the file as protobuf
//! ([`uploaded_file`]). A ticket's or a link's path must be the endpoint's
//! for its file: the host never sends a token anywhere else.

use kizuna_client_core::backend::media::{
    ChannelFile, ChannelFilesPage, DownloadLink, DownloadLinks, FileKind, FilePreview, FileState,
    MediaFile, PictureFor, PictureKind, UploadTicket, download_path, upload_path,
};
use kizuna_client_core::backend::{BackendError, MediaCommand, MediaReply};
use kizuna_contract_envelope::{Any, Message as _};
use kizuna_contract_media as media;

use super::ids::{id, ids, maybe_id, optional_id, to_wire};
use super::{Fault, Request, decode};

pub(super) fn request(command: &MediaCommand) -> Request {
    match command {
        MediaCommand::BeginUpload {
            channel,
            filename,
            size_bytes,
        } => Request::new(
            media::BEGIN_UPLOAD,
            &media::BeginUpload {
                channel_id: channel.to_wire(),
                filename: filename.clone(),
                size_bytes: *size_bytes,
            },
        ),
        MediaCommand::BeginPreview(spec) => Request::new(
            media::BEGIN_PREVIEW,
            &media::BeginPreview {
                attachment_id: spec.file.to_wire(),
                size_bytes: spec.draft.size_bytes,
                width: spec.draft.width,
                height: spec.draft.height,
                duration_ms: spec.draft.duration_ms,
                blurhash: spec.draft.blurhash.clone(),
            },
        ),
        MediaCommand::BeginPicture(spec) => Request::new(
            media::BEGIN_PICTURE,
            &media::BeginPicture {
                kind: match spec.of {
                    PictureFor::Avatar => media::PictureKind::Avatar,
                    PictureFor::Icon(_) => media::PictureKind::Icon,
                }
                .into(),
                workspace_id: optional_id(spec.workspace()),
                size_bytes: spec.size_bytes,
            },
        ),
        MediaCommand::CancelUpload { file } => Request::new(
            media::CANCEL_UPLOAD,
            &media::CancelUpload {
                attachment_id: file.to_wire(),
            },
        ),
        MediaCommand::AuthorizeDownloads { files } => Request::new(
            media::AUTHORIZE_DOWNLOADS,
            &media::AuthorizeDownloads {
                attachment_ids: to_wire(files),
            },
        ),
        MediaCommand::FetchChannelFiles(query) => Request::new(
            media::FETCH_CHANNEL_FILES,
            &media::FetchChannelFiles {
                channel_id: query.channel.to_wire(),
                before_id: optional_id(query.before),
                kind: kind(query.kind).into(),
                limit: query.limit,
            },
        ),
    }
}

pub(super) fn reply(command: &MediaCommand, any: &Any) -> Result<MediaReply, Fault> {
    Ok(match command {
        MediaCommand::BeginUpload { .. }
        | MediaCommand::BeginPreview(_)
        | MediaCommand::BeginPicture(_) => {
            MediaReply::UploadBegun(ticket(decode(any, media::UPLOAD_BEGUN_TYPE)?)?)
        }
        MediaCommand::CancelUpload { .. } => {
            MediaReply::Cancelled(Box::new(file(decode(any, media::ATTACHMENT_TYPE)?)?))
        }
        MediaCommand::AuthorizeDownloads { .. } => {
            let got: media::DownloadLinks = decode(any, media::DOWNLOAD_LINKS_TYPE)?;
            MediaReply::DownloadLinks(DownloadLinks {
                links: got.links.into_iter().map(link).collect::<Result<_, _>>()?,
                refused: ids(&got.refused)?,
            })
        }
        MediaCommand::FetchChannelFiles(_) => {
            let page: media::ChannelFiles = decode(any, media::CHANNEL_FILES_TYPE)?;
            MediaReply::ChannelFiles(ChannelFilesPage {
                files: page
                    .files
                    .into_iter()
                    .map(channel_file)
                    .collect::<Result<_, _>>()?,
                next_before: maybe_id(&page.next_before_id)?,
            })
        }
    })
}

/// The upload endpoint's answer to a good upload (`200`, protobuf): the
/// file now (ready, or quarantined).
///
/// # Errors
/// [`BackendError::NotUnderstood`]: bytes that don't decode, or a bad id.
pub fn uploaded_file(body: &[u8]) -> Result<MediaFile, BackendError> {
    let got = media::Attachment::decode(body).map_err(|_| BackendError::NotUnderstood)?;
    file(got).map_err(|_| BackendError::NotUnderstood)
}

/// A kind of file as the contract has it.
fn kind(kind: FileKind) -> media::FileKind {
    match kind {
        FileKind::Any => media::FileKind::Any,
        FileKind::Images => media::FileKind::Images,
        FileKind::Videos => media::FileKind::Videos,
        FileKind::Audio => media::FileKind::Audio,
        FileKind::Other => media::FileKind::Other,
    }
}

/// A file as the app keeps it; one in no state the app knows isn't
/// understood.
fn file(a: media::Attachment) -> Result<MediaFile, Fault> {
    let state = match a.state() {
        media::AttachmentState::Uploading => FileState::Uploading,
        media::AttachmentState::Ready => FileState::Ready,
        media::AttachmentState::Quarantined => FileState::Quarantined,
        media::AttachmentState::Failed => FileState::Failed,
        media::AttachmentState::Deleted => FileState::Deleted,
        media::AttachmentState::Unspecified => return Err(Fault::NotUnderstood),
    };
    let picture = match a.picture() {
        media::PictureKind::None => None,
        media::PictureKind::Avatar => Some(PictureKind::Avatar),
        media::PictureKind::Icon => Some(PictureKind::Icon),
    };
    let preview = match a.preview {
        Some(p) => Some(FilePreview {
            id: id(&p.id)?,
            content_type: p.content_type,
            width: p.width,
            height: p.height,
        }),
        None => None,
    };
    Ok(MediaFile {
        id: id(&a.id)?,
        channel: maybe_id(&a.channel_id)?,
        preview_of: maybe_id(&a.preview_of)?,
        state,
        filename: a.filename,
        content_type: a.content_type,
        size_bytes: a.size_bytes,
        width: a.width,
        height: a.height,
        duration_ms: a.duration_ms,
        blurhash: a.blurhash,
        preview,
        picture,
    })
}

/// Where to upload: only to the upload endpoint, for the file begun, with
/// a token.
fn ticket(b: media::UploadBegun) -> Result<UploadTicket, Fault> {
    let file = id(&b.attachment_id)?;
    if b.upload_path != upload_path(file) || b.upload_token.is_empty() {
        return Err(Fault::NotUnderstood);
    }
    Ok(UploadTicket {
        file,
        path: b.upload_path,
        token: b.upload_token,
        expires_at_ms: b.expires_at_ms,
    })
}

/// A download link: only the download endpoint's, for its file, with a
/// token.
fn link(l: media::DownloadLink) -> Result<DownloadLink, Fault> {
    let file = id(&l.attachment_id)?;
    let token = l
        .path
        .strip_prefix(download_path(file).as_str())
        .and_then(|rest| rest.strip_prefix("?token="));
    if token.is_none_or(str::is_empty) {
        return Err(Fault::NotUnderstood);
    }
    Ok(DownloadLink {
        file,
        path: l.path,
        expires_at_ms: l.expires_at_ms,
    })
}

/// A file sent in a channel.
fn channel_file(f: media::ChannelFile) -> Result<ChannelFile, Fault> {
    Ok(ChannelFile {
        file: file(f.file.ok_or(Fault::NotUnderstood)?)?,
        message: id(&f.message_id)?,
        author: id(&f.author_id)?,
        sent_at_ms: f.sent_at_ms,
    })
}
