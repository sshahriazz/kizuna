//! Media (C24): files begun, uploaded, sent, listed and read; previews;
//! pictures on a profile and a workspace; cancelling.

use super::*;
use crate::backend::media::{
    AttachmentId, ChannelFilesQuery, FileKind, FileState, MediaErrorCode, PictureFor, PictureSpec,
    PreviewDraft, UploadTicket, limits, upload_path,
};
use crate::backend::{
    IdentityCommand, IdentityReply, MediaCommand, MediaReply, MessageId, ProfilePatch, SendOptions,
    messages,
};
use crate::mock_backend::media_transfer::NOT_AVAILABLE;

/// A PNG's header: all the checks read (`width` × `height` pixels).
pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

fn media(b: &mut MockBackend, command: MediaCommand) -> Result<MediaReply, BackendError> {
    answer(b, Command::Media(command)).map(|r| match r {
        Reply::Media(r) => r,
        other => panic!("media's answer, got {other:?}"),
    })
}

fn begin(b: &mut MockBackend, channel: ChannelId, name: &str, size: usize) -> UploadTicket {
    let begun = media(
        b,
        MediaCommand::BeginUpload {
            channel,
            filename: name.into(),
            size_bytes: size as u64,
        },
    );
    let Ok(MediaReply::UploadBegun(ticket)) = begun else {
        panic!("begun: {begun:?}")
    };
    ticket
}

/// `bytes` begun as `name` in `channel` and uploaded: the file's id.
fn uploaded(b: &mut MockBackend, channel: ChannelId, name: &str, bytes: &[u8]) -> AttachmentId {
    let t = begin(b, channel, name, bytes.len());
    b.upload(t.file, &t.token, bytes).unwrap().id
}

/// `files` sent in `channel` with no words, as the app sends them.
fn send_with(
    b: &mut MockBackend,
    channel: ChannelId,
    files: &[AttachmentId],
) -> Result<Reply, BackendError> {
    answer(
        b,
        Command::Messaging(MessagingCommand::SendMessage {
            channel,
            text: "  ".into(),
            options: SendOptions {
                files: files.to_vec(),
                ..SendOptions::default()
            },
        }),
    )
}

/// The message `files` went with; `None` if it was refused.
fn sent_with(b: &mut MockBackend, channel: ChannelId, files: &[AttachmentId]) -> Option<MessageId> {
    match send_with(b, channel, files) {
        Ok(Reply::Messaging(MessagingReply::MessageSent { id, .. })) => Some(id),
        _ => None,
    }
}

fn refused_with(code: ErrorCode, why: &str) -> Result<MediaReply, BackendError> {
    Err(BackendError::Api(ApiError::new(code, why)))
}

/// The code `result` was refused with (malformed requests: the gateway's
/// words are in no contract, so only the code is checked).
fn refused_as(result: Result<MediaReply, BackendError>) -> Option<ErrorCode> {
    match result {
        Err(BackendError::Api(e)) => e.code.known(),
        _ => None,
    }
}

fn general_of_a_team(b: &mut MockBackend) -> (Workspace, ChannelId) {
    let w = make(b, "Acme", WorkspaceKind::Team);
    let general = fetch(b, w.id).channel_named("general").unwrap().id;
    (w, general)
}

fn page(
    b: &mut MockBackend,
    query: ChannelFilesQuery,
) -> (Vec<AttachmentId>, Option<AttachmentId>) {
    let Ok(MediaReply::ChannelFiles(page)) = media(b, MediaCommand::FetchChannelFiles(query))
    else {
        panic!("a page")
    };
    (
        page.files.iter().map(|f| f.file.id).collect(),
        page.next_before,
    )
}

#[test]
fn files_are_begun_uploaded_sent_and_listed() {
    let mut b = MockBackend::connected();
    let (_, general) = general_of_a_team(&mut b);
    let begin_as = |channel, filename: &str, size_bytes| MediaCommand::BeginUpload {
        channel,
        filename: filename.into(),
        size_bytes,
    };
    // Its name, its size, then the channel, as the server checks them.
    assert_eq!(
        media(&mut b, begin_as(foreign_id(9), "", limits::SIZE_MAX + 1)),
        refused_with(ErrorCode::Invalid, limits::BAD_FILENAME)
    );
    assert_eq!(
        media(
            &mut b,
            begin_as(foreign_id(9), "a.txt", limits::SIZE_MAX + 1)
        ),
        refused_with(ErrorCode::Invalid, limits::TOO_LARGE)
    );
    assert_eq!(
        media(&mut b, begin_as(foreign_id(9), "a.txt", 1)),
        refused_with(ErrorCode::Forbidden, limits::CANNOT_ATTACH)
    );

    let t = begin(&mut b, general, " notes.txt ", 5);
    assert_eq!(t.path, upload_path(t.file));
    assert_eq!(t.token.len(), 64);
    let expired = |e: Result<_, crate::backend::media::MediaError>| e.unwrap_err().code;
    assert_eq!(
        expired(b.upload(t.file, "wrong", b"hello")),
        MediaErrorCode::Expired
    );
    // Cut short: the token is spent and the file failed.
    assert_eq!(
        expired(b.upload(t.file, &t.token, b"hel")),
        MediaErrorCode::Incomplete
    );
    assert_eq!(
        expired(b.upload(t.file, &t.token, b"hello")),
        MediaErrorCode::Expired
    );
    let t = begin(&mut b, general, "notes.txt", 5);
    assert_eq!(
        expired(b.upload(t.file, &t.token, b"hello!")),
        MediaErrorCode::TooLarge
    );
    let t = begin(&mut b, general, "run.sh", 9);
    assert_eq!(
        b.upload(t.file, &t.token, b"#!/bin/sh")
            .unwrap_err()
            .message,
        limits::NOT_ALLOWED
    );

    let t = begin(&mut b, general, "notes.txt", 5);
    let file = b.upload(t.file, &t.token, b"hello").unwrap();
    assert_eq!(
        (
            file.state,
            file.content_type.as_str(),
            file.filename.as_str()
        ),
        (FileState::Ready, "text/plain; charset=utf-8", "notes.txt")
    );
    // Not sent: not listed.
    let first = |kind| ChannelFilesQuery::first(general, kind);
    assert_eq!(page(&mut b, first(FileKind::Any)), (vec![], None));
    let picture = uploaded(&mut b, general, "cat.png", &png(64, 48));
    assert!(sent_with(&mut b, general, &[file.id, picture]).is_some());
    assert_eq!(sent_with(&mut b, general, &[file.id]), None, "sent already");
    assert_eq!(
        page(&mut b, first(FileKind::Any)),
        (vec![picture, file.id], None)
    );
    assert_eq!(page(&mut b, first(FileKind::Images)), (vec![picture], None));
    assert_eq!(page(&mut b, first(FileKind::Other)), (vec![file.id], None));
    let one = ChannelFilesQuery {
        limit: 1,
        ..first(FileKind::Any)
    };
    assert_eq!(page(&mut b, one.clone()), (vec![picture], Some(picture)));
    let next = ChannelFilesQuery {
        before: Some(picture),
        ..one
    };
    assert_eq!(page(&mut b, next), (vec![file.id], None));
    let past = ChannelFilesQuery {
        limit: limits::FILES_PAGE_MAX + 1,
        ..first(FileKind::Any)
    };
    assert_eq!(
        refused_as(media(&mut b, MediaCommand::FetchChannelFiles(past))),
        Some(ErrorCode::Invalid)
    );
    assert_eq!(
        media(
            &mut b,
            MediaCommand::FetchChannelFiles(ChannelFilesQuery::first(foreign_id(9), FileKind::Any))
        ),
        refused_with(ErrorCode::Forbidden, messages::CANNOT_READ)
    );
}

#[test]
fn downloads_are_granted_for_what_the_person_may_read() {
    let mut b = MockBackend::connected();
    let (_, general) = general_of_a_team(&mut b);
    let file = uploaded(&mut b, general, "notes.txt", b"hello");
    let waiting = begin(&mut b, general, "later.txt", 3).file;
    let nobody: AttachmentId = foreign_id(3);
    let Ok(MediaReply::DownloadLinks(links)) = media(
        &mut b,
        MediaCommand::AuthorizeDownloads {
            files: vec![file, waiting, nobody],
        },
    ) else {
        panic!("links")
    };
    assert_eq!(links.refused, [waiting, nobody]);
    let [link] = links.links.as_slice() else {
        panic!("one link: {links:?}")
    };
    assert_eq!(link.file, file);
    assert_eq!(b.download(&link.path).unwrap(), b"hello");
    let forged = link.path.replace("?token=", "?token=0");
    assert_eq!(b.download(&forged).unwrap_err().message, NOT_AVAILABLE);
    // Each once, and not too many.
    assert_eq!(
        refused_as(media(
            &mut b,
            MediaCommand::AuthorizeDownloads {
                files: vec![file, file]
            }
        )),
        Some(ErrorCode::Invalid)
    );
    let many = (0..=limits::DOWNLOADS_MAX as u32).map(foreign_id).collect();
    assert_eq!(
        media(&mut b, MediaCommand::AuthorizeDownloads { files: many }),
        refused_with(ErrorCode::Invalid, limits::TOO_MANY_DOWNLOADS)
    );
}

#[test]
fn a_preview_fits_its_file() {
    let mut b = MockBackend::connected();
    let (_, general) = general_of_a_team(&mut b);
    let text = uploaded(&mut b, general, "notes.txt", b"hello");
    let photo = uploaded(&mut b, general, "photo.png", &png(1280, 960));
    let spec = |file, size_bytes| {
        PreviewDraft {
            size_bytes,
            width: 0,
            height: 0,
            duration_ms: 0,
            blurhash: String::new(),
        }
        .of(file)
    };
    let preview = |b: &mut MockBackend, spec| media(b, MediaCommand::BeginPreview(spec));
    assert_eq!(
        preview(&mut b, spec(photo, 0)),
        refused_with(ErrorCode::Invalid, limits::BAD_PREVIEW)
    );
    assert_eq!(
        preview(&mut b, spec(text, 10)),
        refused_with(ErrorCode::Forbidden, limits::CANNOT_PREVIEW)
    );
    let small = png(64, 64);
    let Ok(MediaReply::UploadBegun(t)) = preview(&mut b, spec(photo, small.len() as u64)) else {
        panic!("begun")
    };
    // A square doesn't fit a 4:3 photo; that upload fails.
    assert_eq!(
        b.upload(t.file, &t.token, &small).unwrap_err().message,
        limits::BAD_PREVIEW
    );
    let shaped = png(64, 48);
    let Ok(MediaReply::UploadBegun(t)) = preview(&mut b, spec(photo, shaped.len() as u64)) else {
        panic!("begun again")
    };
    let done = b.upload(t.file, &t.token, &shaped).unwrap();
    assert_eq!(done.preview_of, Some(photo));
    assert_eq!(
        preview(&mut b, spec(photo, 10)),
        refused_with(ErrorCode::Forbidden, limits::CANNOT_PREVIEW),
        "it has one"
    );
    sent_with(&mut b, general, &[photo]).unwrap();
    let Ok(MediaReply::ChannelFiles(page)) = media(
        &mut b,
        MediaCommand::FetchChannelFiles(ChannelFilesQuery::first(general, FileKind::Any)),
    ) else {
        panic!("a page")
    };
    let shown = page.files[0].file.preview.clone().unwrap();
    assert_eq!((shown.id, shown.width, shown.height), (done.id, 64, 48));
}

#[test]
fn pictures_go_on_the_profile_and_the_workspace() {
    let mut b = MockBackend::connected();
    let (w, _) = general_of_a_team(&mut b);
    let picture = |b: &mut MockBackend, of, size_bytes| {
        media(
            b,
            MediaCommand::BeginPicture(PictureSpec { of, size_bytes }),
        )
    };
    assert_eq!(
        picture(&mut b, PictureFor::Avatar, 0),
        refused_with(ErrorCode::Invalid, limits::BAD_PICTURE)
    );
    assert_eq!(
        picture(&mut b, PictureFor::Icon(foreign_id(4)), 10),
        refused_with(ErrorCode::Forbidden, limits::CANNOT_PICTURE)
    );
    let square = png(128, 128);
    let Ok(MediaReply::UploadBegun(t)) = picture(&mut b, PictureFor::Avatar, square.len() as u64)
    else {
        panic!("begun")
    };
    let avatar = b.upload(t.file, &t.token, &square).unwrap().id;
    let patch = |id: AttachmentId| {
        let mut p = ProfilePatch::default();
        p.0.avatar_id = id.to_wire();
        Command::Identity(IdentityCommand::UpdateProfile(p))
    };
    let Ok(Reply::Identity(IdentityReply::Profile(me))) = answer(&mut b, patch(avatar)) else {
        panic!("the profile")
    };
    assert_eq!(me.avatar, Some(avatar));
    assert_eq!(
        answer(&mut b, patch(foreign_id(5))),
        Err(BackendError::Api(ApiError::new(
            ErrorCode::Invalid,
            kizuna_contract_identity::profiles::BAD_AVATAR
        )))
    );

    let Ok(MediaReply::UploadBegun(t)) =
        picture(&mut b, PictureFor::Icon(w.id), square.len() as u64)
    else {
        panic!("begun")
    };
    let icon = b.upload(t.file, &t.token, &square).unwrap().id;
    let mut change = crate::backend::WorkspaceChange::of(w.id);
    change.icon = Some(Some(icon));
    let Ok(Reply::Directory(DirectoryReply::WorkspaceUpdated(now))) = answer(
        &mut b,
        Command::Directory(DirectoryCommand::UpdateWorkspace(change)),
    ) else {
        panic!("updated")
    };
    assert_eq!(now.about.icon, Some(icon));
    // An avatar isn't an icon.
    let mut change = crate::backend::WorkspaceChange::of(w.id);
    change.icon = Some(Some(avatar));
    assert_eq!(
        answer(
            &mut b,
            Command::Directory(DirectoryCommand::UpdateWorkspace(change))
        ),
        Err(BackendError::Api(ApiError::new(
            ErrorCode::Invalid,
            kizuna_contract_directory::BAD_ICON
        )))
    );
    // Not square: refused at the upload.
    let wide = png(128, 64);
    let Ok(MediaReply::UploadBegun(t)) = picture(&mut b, PictureFor::Avatar, wide.len() as u64)
    else {
        panic!("begun")
    };
    assert_eq!(
        b.upload(t.file, &t.token, &wide).unwrap_err().message,
        limits::BAD_PICTURE
    );
}

#[test]
fn files_not_sent_can_be_cancelled() {
    let mut b = MockBackend::connected();
    let (_, general) = general_of_a_team(&mut b);
    let waiting = begin(&mut b, general, "later.txt", 3).file;
    let Ok(MediaReply::Cancelled(gone)) =
        media(&mut b, MediaCommand::CancelUpload { file: waiting })
    else {
        panic!("cancelled")
    };
    assert_eq!((gone.id, gone.state), (waiting, FileState::Deleted));
    let cant = refused_with(ErrorCode::Forbidden, limits::CANT_CANCEL);
    assert_eq!(
        media(&mut b, MediaCommand::CancelUpload { file: waiting }),
        cant
    );
    let sent = uploaded(&mut b, general, "notes.txt", b"hello");
    sent_with(&mut b, general, &[sent]).unwrap();
    assert_eq!(
        media(&mut b, MediaCommand::CancelUpload { file: sent }),
        cant
    );
}

#[test]
fn a_send_carries_its_files_once() {
    let mut b = MockBackend::connected();
    let (_, general) = general_of_a_team(&mut b);
    let send = |b: &mut MockBackend, files: Vec<AttachmentId>| send_with(b, general, &files);
    let refused = |code: ErrorCode, why: &str| -> Result<Reply, BackendError> {
        Err(BackendError::Api(ApiError::new(code, why)))
    };
    // No words and no files: nothing to send.
    assert_eq!(
        send(&mut b, vec![]),
        refused(ErrorCode::Invalid, messages::EMPTY_BODY)
    );
    let notes = uploaded(&mut b, general, "notes.txt", b"hello");
    let Ok(Reply::Messaging(MessagingReply::MessageSent { id, .. })) = send(&mut b, vec![notes])
    else {
        panic!("files alone are a message")
    };
    let Ok(MediaReply::ChannelFiles(listed)) = media(
        &mut b,
        MediaCommand::FetchChannelFiles(ChannelFilesQuery::first(general, FileKind::Any)),
    ) else {
        panic!("a page")
    };
    let [shown] = listed.files.as_slice() else {
        panic!("the file is listed: {listed:?}")
    };
    assert_eq!((shown.file.id, shown.message), (notes, id));
    // The message carries the file, as its row shows it.
    let Ok(Reply::Messaging(MessagingReply::History(h))) = answer(
        &mut b,
        Command::Messaging(MessagingCommand::FetchHistory {
            channel: general,
            anchor: crate::backend::HistoryAnchor::Latest,
            limit: 10,
        }),
    ) else {
        panic!("a page")
    };
    let posted = h.messages.iter().find(|m| m.id == id).expect("posted");
    let files: Vec<(AttachmentId, &str)> = posted
        .attachments
        .iter()
        .map(|f| (f.id, f.filename.as_str()))
        .collect();
    assert_eq!(files, [(notes, "notes.txt")]);
    // Sent once; not uploaded yet; nobody's; too many; twice in one send.
    assert_eq!(
        send(&mut b, vec![notes]),
        refused(ErrorCode::Invalid, limits::NOT_READY)
    );
    let waiting = begin(&mut b, general, "later.txt", 3).file;
    assert_eq!(
        send(&mut b, vec![waiting]),
        refused(ErrorCode::Invalid, limits::NOT_READY)
    );
    assert_eq!(
        send(&mut b, vec![foreign_id(6)]),
        refused(ErrorCode::Invalid, limits::NOT_READY)
    );
    let many = (0..=limits::ATTACHMENTS_MAX as u32)
        .map(foreign_id)
        .collect();
    assert_eq!(
        send(&mut b, many),
        refused(ErrorCode::Invalid, limits::TOO_MANY_ATTACHMENTS)
    );
    let fresh = uploaded(&mut b, general, "more.txt", b"again");
    assert!(matches!(
        send(&mut b, vec![fresh, fresh]),
        Err(BackendError::Api(e)) if e.code.known() == Some(ErrorCode::Invalid)
    ));
}
