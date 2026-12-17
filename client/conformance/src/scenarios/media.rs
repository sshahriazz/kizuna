//! Media's commands (C24) about files: beginning an upload (and the bytes
//! after it, on the upload endpoint), cancelling one, download links (and
//! reading with one), and a channel's files. Previews and pictures are
//! `pictures`. The bytes go as the desktop's host sends them
//! ([`World::upload`], [`World::download`]); files go with a message as the
//! app sends them (`messaging.send_message` with `attachment_ids`, F-C24).

use kizuna_client_core::backend::media::{
    ChannelFilesQuery, FileKind, FileState, MediaErrorCode, MediaFile, TransferFailure,
    UploadTicket, upload_path,
};
use kizuna_client_core::backend::{
    AttachmentId, ChannelId, Command, ErrorCode, MediaCommand, MediaReply, MessageId,
    MessagingCommand, MessagingReply, Reply, SendOptions,
};
use kizuna_contract_media as media;
use kizuna_contract_messaging as messaging;

use super::{general_of_a_team, numbered, sorted, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "begin_upload",
        covers: &[media::BEGIN_UPLOAD],
        run: begin_upload,
    },
    Scenario {
        name: "cancel_upload",
        covers: &[media::CANCEL_UPLOAD],
        run: cancel_upload,
    },
    Scenario {
        name: "authorize_downloads",
        covers: &[media::AUTHORIZE_DOWNLOADS],
        run: authorize_downloads,
    },
    Scenario {
        name: "fetch_channel_files",
        covers: &[media::FETCH_CHANNEL_FILES],
        run: fetch_channel_files,
    },
    Scenario {
        name: "send_message_with_files",
        covers: &[messaging::SEND_MESSAGE],
        run: send_message_with_files,
    },
];

/// `command` is refused as malformed (a repeated id, a limit too high):
/// its code is checked, not its words (the gateway's, in no contract).
fn malformed(w: &mut dyn World, command: impl Into<Command>) -> Result<(), Failure> {
    let command = command.into();
    let e = w.me().refusal(command.clone())?;
    ensure!(
        e.code == ErrorCode::Invalid,
        "{command:?}: refused with {e:?}, expected {:?}",
        ErrorCode::Invalid
    );
    Ok(())
}

/// Media's reply to `command`.
pub(super) fn ask(w: &mut dyn World, command: MediaCommand) -> Result<MediaReply, Failure> {
    let command = Command::from(command);
    match w.me().ask(command.clone())? {
        Ok(Reply::Media(reply)) => Ok(reply),
        other => Err(Failure::new(format!("{command:?} answered {other:?}"))),
    }
}

/// The ticket `command` (a begin) answers with.
pub(super) fn begun(w: &mut dyn World, command: MediaCommand) -> Result<UploadTicket, Failure> {
    let ticket = want!(ask(w, command)?, MediaReply::UploadBegun(t) => t);
    same!(ticket.path, upload_path(ticket.file), "where its bytes go");
    Ok(ticket)
}

/// `bytes` uploaded with `ticket`: the file, or why not.
pub(super) fn sent_up(
    w: &mut dyn World,
    ticket: &UploadTicket,
    bytes: &[u8],
) -> Result<MediaFile, Failure> {
    w.upload(ticket, bytes)
        .map_err(|f| Failure::new(format!("uploading {}: {f:?}", ticket.file)))
}

/// `bytes`, named `filename`, begun in `channel` and uploaded.
pub(super) fn uploaded(
    w: &mut dyn World,
    channel: ChannelId,
    filename: &str,
    bytes: &[u8],
) -> Result<MediaFile, Failure> {
    let ticket = begun(w, begin(channel, filename, bytes.len()))?;
    sent_up(w, &ticket, bytes)
}

pub(super) fn begin(channel: ChannelId, filename: &str, size: usize) -> MediaCommand {
    MediaCommand::BeginUpload {
        channel,
        filename: filename.into(),
        size_bytes: u64::try_from(size).unwrap_or(u64::MAX),
    }
}

/// `files` sent in `channel` with no words, as the app sends them.
fn with_files(channel: ChannelId, files: &[AttachmentId]) -> MessagingCommand {
    MessagingCommand::SendMessage {
        channel,
        text: String::new(),
        options: SendOptions {
            files: files.to_vec(),
            ..SendOptions::default()
        },
    }
}

/// The person sends `files` in `channel` with a message: its id.
pub(super) fn send_files(
    w: &mut dyn World,
    channel: ChannelId,
    files: &[AttachmentId],
) -> Result<MessageId, Failure> {
    let sent = w.me().messaging(with_files(channel, files))?;
    Ok(want!(sent, MessagingReply::MessageSent { id, .. } => id))
}

/// Why an upload failed, by its code alone.
pub(super) fn code(r: Result<MediaFile, TransferFailure>) -> Option<MediaErrorCode> {
    r.err().and_then(|f| f.code)
}

fn begin_upload(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let unnamed = begin(general, " .. ", 1);
    w.me()
        .refused(unnamed, ErrorCode::Invalid, media::BAD_FILENAME)?;
    let huge = MediaCommand::BeginUpload {
        channel: general,
        filename: "huge.bin".into(),
        size_bytes: media::SIZE_MAX + 1,
    };
    w.me().refused(huge, ErrorCode::Invalid, media::TOO_LARGE)?;
    let nowhere = begin(unknown(), "notes.txt", 5);
    w.me()
        .refused(nowhere, ErrorCode::Forbidden, media::CANNOT_ATTACH)?;

    // Begun, then its bytes: typed by what they are, named as begun.
    let ticket = begun(w, begin(general, " notes.txt ", 11))?;
    let file = sent_up(w, &ticket, b"hello world")?;
    same!(
        (file.id, file.state, file.channel, file.size_bytes),
        (ticket.file, FileState::Ready, Some(general), 11),
        "the file uploaded"
    );
    same!(
        (file.filename.as_str(), file.content_type.as_str()),
        ("notes.txt", "text/plain; charset=utf-8"),
        "its name and type"
    );
    // Its token is spent.
    same!(
        code(w.upload(&ticket, b"hello world")),
        Some(MediaErrorCode::Expired),
        "the same ticket again"
    );
    // Fewer bytes than begun with, and a program: refused (and failed).
    let short = begun(w, begin(general, "short.txt", 10))?;
    same!(
        code(w.upload(&short, b"hey")),
        Some(MediaErrorCode::Incomplete),
        "too few bytes"
    );
    let program = b"MZ\x90\x00 a program".to_vec();
    let exe = begun(w, begin(general, "setup.exe", program.len()))?;
    same!(
        code(w.upload(&exe, &program)),
        Some(MediaErrorCode::NotAllowed),
        "a program"
    );
    Ok(())
}

fn cancel_upload(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let cancel = |file| MediaCommand::CancelUpload { file };
    let ticket = begun(w, begin(general, "draft.txt", 5))?;
    let gone = want!(ask(w, cancel(ticket.file))?, MediaReply::Cancelled(f) => f);
    same!(
        (gone.id, gone.state),
        (ticket.file, FileState::Deleted),
        "cancelled"
    );
    same!(
        code(w.upload(&ticket, b"hello")),
        Some(MediaErrorCode::Expired),
        "its ticket"
    );
    let cant = (ErrorCode::Forbidden, media::CANT_CANCEL);
    w.me().refused(cancel(ticket.file), cant.0, cant.1)?;
    w.me().refused(cancel(unknown()), cant.0, cant.1)?;
    // Uploaded, it can still be cancelled until it is sent.
    let kept = uploaded(w, general, "kept.txt", b"kept")?;
    let sent = uploaded(w, general, "sent.txt", b"sent")?;
    send_files(w, general, &[sent.id])?;
    w.me().refused(cancel(sent.id), cant.0, cant.1)?;
    let gone = want!(ask(w, cancel(kept.id))?, MediaReply::Cancelled(f) => f);
    same!(gone.state, FileState::Deleted, "an uploaded file cancelled");
    Ok(())
}

fn authorize_downloads(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let authorize = |files: Vec<AttachmentId>| MediaCommand::AuthorizeDownloads { files };
    let mine = uploaded(w, general, "mine.txt", b"only mine")?;
    let nobody = unknown();
    let given = want!(
        ask(w, authorize(vec![mine.id, nobody]))?,
        MediaReply::DownloadLinks(l) => l
    );
    same!(given.refused, vec![nobody], "refused: what isn't there");
    let [link] = &given.links[..] else {
        return Err(Failure::new(format!("one link: {given:?}")));
    };
    same!(link.file, mine.id, "the link's file");
    // The person's own file, not sent yet, reads back as uploaded.
    let read = w
        .download(&link.path)
        .map_err(|f| Failure::new(format!("reading {}: {f:?}", link.path)))?;
    same!(read, b"only mine".to_vec(), "what it reads");
    // A link that names another file reads nothing.
    let other = link
        .path
        .replacen(&mine.id.to_string(), &nobody.to_string(), 1);
    same!(
        w.download(&other).map_err(|f| f.code),
        Err(Some(MediaErrorCode::NotFound)),
        "another file with its token"
    );

    let too_many: Vec<AttachmentId> = (1..=media::DOWNLOADS_MAX + 1).map(numbered).collect();
    let refusal = (ErrorCode::Invalid, media::TOO_MANY_DOWNLOADS);
    w.me().refused(authorize(too_many), refusal.0, refusal.1)?;
    let twice = authorize(vec![mine.id, mine.id]);
    malformed(w, twice)
}

fn fetch_channel_files(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let fetch = |w: &mut dyn World, query: ChannelFilesQuery| {
        Ok::<_, Failure>(want!(
            ask(w, MediaCommand::FetchChannelFiles(query))?,
            MediaReply::ChannelFiles(page) => page
        ))
    };
    let first = |kind| ChannelFilesQuery::first(general, kind);
    let empty = fetch(w, first(FileKind::Any))?;
    ensure!(empty.files.is_empty(), "nothing sent yet: {empty:?}");

    let notes = uploaded(w, general, "notes.txt", b"plain words")?;
    let photo = uploaded(w, general, "photo.png", &super::pictures::png(64, 48))?;
    let unsent = uploaded(w, general, "unsent.txt", b"not sent")?;
    let message = send_files(w, general, &[notes.id, photo.id])?;
    let all = fetch(w, first(FileKind::Any))?;
    let ids: Vec<AttachmentId> = all.files.iter().map(|f| f.file.id).collect();
    same!(
        sorted(ids),
        sorted(vec![notes.id, photo.id]),
        "the files sent"
    );
    ensure!(
        !all.files.iter().any(|f| f.file.id == unsent.id),
        "unsent shows"
    );
    ensure!(
        all.files
            .iter()
            .all(|f| f.message == message && f.author == w.my_id()),
        "who sent them, with what: {all:?}"
    );
    same!(all.next_before, None, "one page");
    let images = fetch(w, first(FileKind::Images))?;
    let only: Vec<AttachmentId> = images.files.iter().map(|f| f.file.id).collect();
    same!(only, vec![photo.id], "images");

    // A page at a time: newest first, then the rest.
    let one = fetch(
        w,
        ChannelFilesQuery {
            limit: 1,
            ..first(FileKind::Any)
        },
    )?;
    let [newest] = &one.files[..] else {
        return Err(Failure::new(format!("one file: {one:?}")));
    };
    same!(
        one.next_before,
        Some(newest.file.id),
        "where the next page starts"
    );
    let rest = fetch(
        w,
        ChannelFilesQuery {
            before: one.next_before,
            ..first(FileKind::Any)
        },
    )?;
    let older: Vec<AttachmentId> = rest.files.iter().map(|f| f.file.id).collect();
    ensure!(
        older.len() == 1 && !older.contains(&newest.file.id),
        "the rest: {rest:?}"
    );

    let too_long = ChannelFilesQuery {
        limit: media::FILES_PAGE_MAX + 1,
        ..first(FileKind::Any)
    };
    let fetch_too_long = MediaCommand::FetchChannelFiles(too_long);
    malformed(w, fetch_too_long)?;
    let nowhere =
        MediaCommand::FetchChannelFiles(ChannelFilesQuery::first(unknown(), FileKind::Any));
    w.me()
        .refused(nowhere, ErrorCode::Forbidden, messaging::CANNOT_READ)
}

/// A message may be its files alone; each file the person's, uploaded in
/// that channel and not sent before, at most `ATTACHMENTS_MAX`, each once.
fn send_message_with_files(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    w.me().refused(
        with_files(general, &[]),
        ErrorCode::Invalid,
        messaging::EMPTY_BODY,
    )?;
    let notes = uploaded(w, general, "notes.txt", b"plain words")?;
    let message = send_files(w, general, &[notes.id])?;
    let listed = want!(
        ask(w, MediaCommand::FetchChannelFiles(ChannelFilesQuery::first(general, FileKind::Any)))?,
        MediaReply::ChannelFiles(page) => page
    );
    let sent: Vec<(AttachmentId, MessageId)> = listed
        .files
        .iter()
        .map(|f| (f.file.id, f.message))
        .collect();
    same!(
        sent,
        vec![(notes.id, message)],
        "the file, with its message"
    );

    // Sent already, not uploaded yet, nobody's: none of them can go.
    let not_ready = |w: &mut dyn World, file| {
        w.me().refused(
            with_files(general, &[file]),
            ErrorCode::Invalid,
            media::NOT_READY,
        )
    };
    not_ready(w, notes.id)?;
    let waiting = begun(w, begin(general, "later.txt", 5))?;
    not_ready(w, waiting.file)?;
    not_ready(w, unknown())?;
    let too_many: Vec<AttachmentId> = (1..=media::ATTACHMENTS_MAX + 1).map(numbered).collect();
    w.me().refused(
        with_files(general, &too_many),
        ErrorCode::Invalid,
        media::TOO_MANY_ATTACHMENTS,
    )?;
    let fresh = uploaded(w, general, "fresh.txt", b"fresh")?;
    malformed(w, with_files(general, &[fresh.id, fresh.id]))?;
    // Refused, it wasn't sent: it goes alone.
    send_files(w, general, &[fresh.id]).map(|_| ())
}
