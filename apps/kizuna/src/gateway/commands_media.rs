//! Files (slice 11.1): begin and cancel an upload, and download links;
//! begin a preview (11.2); a channel's files (11.4); begin a picture
//! (11.5).
//! The bytes go over HTTP ([`crate::media_http`]). Split from [`super`]
//! to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_media::{self as media, Message as _};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::workspaces;

/// `media.begin_upload` (post): the file's id and its one-time upload
/// token.
pub(super) async fn begin_upload(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = media::BeginUpload::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .begin_upload(caller.principal, &asked)
        .await
    {
        Ok(begun) => ok(media::UPLOAD_BEGUN_TYPE, begun.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `media.begin_preview` (the uploader's file, unsent): the preview's id
/// and its one-time upload token (11.2).
pub(super) async fn begin_preview(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = media::BeginPreview::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .begin_preview(caller.principal, &asked)
        .await
    {
        Ok(begun) => ok(media::UPLOAD_BEGUN_TYPE, begun.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `media.cancel_upload` (the uploader, unsent): the file, deleted.
pub(super) async fn cancel_upload(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = media::CancelUpload::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .cancel_upload(caller.principal, &asked)
        .await
    {
        Ok(file) => ok(media::ATTACHMENT_TYPE, file.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `media.begin_picture` (signed in; an icon: manage the workspace): the
/// picture's id and its one-time upload token (11.5).
pub(super) async fn begin_picture(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = media::BeginPicture::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .begin_picture(caller.principal, &asked)
        .await
    {
        Ok(begun) => ok(media::UPLOAD_BEGUN_TYPE, begun.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `media.fetch_channel_files` (see): a page of the channel's files,
/// newest first (11.4).
pub(super) async fn fetch_channel_files(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = media::FetchChannelFiles::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_channel_files(caller.principal, &asked)
        .await
    {
        Ok(files) => ok(media::CHANNEL_FILES_TYPE, files.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `media.authorize_downloads` (see): links for the files the caller may
/// read now; the rest refused.
pub(super) async fn authorize_downloads(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = media::AuthorizeDownloads::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .authorize_downloads(caller.principal, &asked)
        .await
    {
        Ok(links) => ok(media::DOWNLOAD_LINKS_TYPE, links.encode_to_vec()),
        Err(err) => refused(&err),
    }
}
