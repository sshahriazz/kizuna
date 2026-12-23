use std::time::Duration;

use kizuna_client_core::backend::media::{
    FileState, MediaErrorCode, TransferFailure, limits, upload_path,
};
use kizuna_client_core::backend::{ApiError, ErrorCode};

use super::*;
use crate::test_id as id;

fn ticket(file: &str) -> UploadTicket {
    UploadTicket {
        file: id(file),
        path: upload_path(id(file)),
        token: "t".into(),
        expires_at_ms: 1,
    }
}

fn begun(file: &str) -> Result<Reply, BackendError> {
    Ok(Reply::Media(MediaReply::UploadBegun(ticket(file))))
}

fn file(name: &str) -> MediaFile {
    MediaFile {
        id: id(name),
        channel: Some(id("general")),
        state: FileState::Ready,
        filename: format!("{name}.png"),
        content_type: "image/png".into(),
        size_bytes: 10,
        width: 64,
        height: 48,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    }
}

fn failure(code: MediaErrorCode) -> TransferFailure {
    TransferFailure {
        code: Some(code),
        message: format!("{code:?}"),
        retry_after: None,
    }
}

fn at(ms: u64) -> Moment {
    Moment::from_millis(ms)
}

/// A file attached in #general, begun as command `command` and answered
/// with a ticket for `name`.
fn sending(u: &mut Uploads, name: &str, command: CommandId) -> UploadId {
    let up = u.add(
        UploadFor::File(id("general")),
        format!("/tmp/{name}"),
        format!("{name}.png"),
        10,
    );
    u.asked(up, command);
    assert_eq!(
        u.replied(command, &begun(name), at(0)),
        [UploadStep::Send(up)]
    );
    up
}

#[test]
fn a_file_is_begun_streamed_ready_and_sent() {
    let mut u = Uploads::default();
    let cat = sending(&mut u, "cat", 1);
    assert!(u.progress(cat, 4));
    assert!(!u.progress(cat, 4), "no news");
    assert!(!u.settled(id("general")));
    assert!(u.ready_files(id("general")).is_empty());
    assert!(u.finished(cat, Ok(file("cat")), at(5)).is_empty());
    assert_eq!(u.ready_files(id("general")), [id("cat")]);
    assert!(u.settled(id("general")));
    // Another channel's composer is its own.
    assert!(u.ready_files(id("random")).is_empty());
    assert!(u.sent(&[id("cat")]).is_empty());
    assert!(u.list().is_empty());
    // Remembered for the run, with where its bytes are here.
    let sent = u.sent_file(id("cat")).expect("remembered");
    assert_eq!(
        (&sent.file, sent.source.as_str()),
        (&file("cat"), "/tmp/cat")
    );
    // An answer for nothing on the list changes nothing.
    assert!(u.replied(9, &begun("dog"), at(6)).is_empty());
}

#[test]
fn busy_goes_again_with_the_same_ticket_while_it_lasts() {
    let mut u = Uploads::default();
    let cat = sending(&mut u, "cat", 1);
    let busy = TransferFailure {
        retry_after: Some(Duration::from_secs(2)),
        ..failure(MediaErrorCode::Busy)
    };
    assert!(u.finished(cat, Err(busy.clone()), at(10)).is_empty());
    assert_eq!(u.next_wake(), Some(at(2010)));
    assert!(u.due(at(2009)).is_empty(), "not yet");
    assert_eq!(u.due(at(2010)), [UploadStep::Send(cat)]);
    assert_eq!(u.next_wake(), None);
    // Waiting would outlast the token: begun again once due.
    let late = at(u64::try_from(limits::UPLOAD_TOKEN_MS).unwrap_or(0));
    assert_eq!(
        u.finished(cat, Err(busy), late),
        [UploadStep::Cancel(id("cat"))]
    );
    assert_eq!(
        u.due(late + Duration::from_secs(2)),
        [UploadStep::Begin(cat)]
    );
}

#[test]
fn a_spent_token_begins_again_then_gives_up_in_the_servers_words() {
    let mut u = Uploads::default();
    let cat = sending(&mut u, "cat", 1);
    let expired = || Err(failure(MediaErrorCode::Expired));
    assert_eq!(
        u.finished(cat, expired(), at(1)),
        [UploadStep::Cancel(id("cat")), UploadStep::Begin(cat)]
    );
    for command in 2..=BEGINS_MAX {
        u.asked(cat, command.into());
        u.replied(command.into(), &begun("cat"), at(1));
        let steps = u.finished(cat, expired(), at(1));
        let last = command == BEGINS_MAX;
        assert_eq!(
            steps.contains(&UploadStep::Begin(cat)),
            !last,
            "begin {command}"
        );
    }
    assert_eq!(
        u.get(cat).map(|c| &c.state),
        Some(&UploadState::Failed("Expired".into()))
    );
    assert!(
        u.settled(id("general")),
        "given up: it doesn't hold the message"
    );
    // Too big: given up at once.
    let dog = sending(&mut u, "dog", 7);
    assert!(
        u.finished(dog, Err(failure(MediaErrorCode::TooLarge)), at(1))
            .is_empty()
    );
    assert!(matches!(
        u.get(dog).map(|d| &d.state),
        Some(UploadState::Failed(_))
    ));
    // Retry begins it afresh.
    assert_eq!(u.retry(dog), [UploadStep::Begin(dog)]);
    u.asked(dog, 8);
    assert_eq!(u.get(dog).map(|d| d.begins), Some(1));
    // A begin refused: given up, in the server's words.
    let refused: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Forbidden, "Not here.").into());
    assert!(u.replied(8, &refused, at(2)).is_empty());
    assert_eq!(
        u.get(dog).map(|d| &d.state),
        Some(&UploadState::Failed("Not here.".into()))
    );
}

#[test]
fn a_preview_waits_for_its_file_and_shows_on_it() {
    let mut u = Uploads::default();
    let photo = sending(&mut u, "photo", 1);
    let draft = PreviewDraft {
        size_bytes: 900,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
    };
    let of = UploadFor::Preview { of: photo, draft };
    let preview = u.add(of.clone(), "/tmp/p".into(), "preview".into(), 900);
    assert_eq!(u.next_wake(), None);
    // The file in: its preview begins.
    assert_eq!(
        u.finished(photo, Ok(file("photo")), at(1)),
        [UploadStep::Begin(preview)]
    );
    assert!(!u.settled(id("general")), "its preview is on its way");
    u.asked(preview, 2);
    assert_eq!(
        u.replied(2, &begun("thumb"), at(2)),
        [UploadStep::Send(preview)]
    );
    let thumb = MediaFile {
        width: 32,
        height: 24,
        preview_of: Some(id("photo")),
        ..file("thumb")
    };
    assert!(u.finished(preview, Ok(thumb), at(3)).is_empty());
    let Some(UploadState::Ready(shown)) = u.get(photo).map(|p| &p.state) else {
        panic!("ready")
    };
    assert_eq!(
        shown.preview.as_ref().map(|p| (p.id, p.width)),
        Some((id("thumb"), 32))
    );
    assert!(u.get(preview).is_none() && u.settled(id("general")));

    // One that fails is dropped: the file goes without.
    let again = u.add(of, "/tmp/p".into(), "preview".into(), 900);
    u.asked(again, 3);
    let refused: Result<Reply, BackendError> =
        Err(ApiError::new(ErrorCode::Forbidden, "No.").into());
    assert!(u.replied(3, &refused, at(4)).is_empty());
    assert!(u.get(again).is_none());
}

#[test]
fn removing_cancels_what_was_begun_and_stops_streams() {
    let mut u = Uploads::default();
    // Its begin still on its way: cancelled once begun.
    let early = u.add(UploadFor::File(id("general")), "a".into(), "a".into(), 1);
    u.asked(early, 1);
    assert!(u.remove(early).is_empty());
    assert_eq!(
        u.replied(1, &begun("early"), at(1)),
        [UploadStep::Cancel(id("early"))]
    );
    // Streaming: stopped and cancelled.
    let going = sending(&mut u, "going", 2);
    assert_eq!(
        u.remove(going),
        [UploadStep::Stop(going), UploadStep::Cancel(id("going"))]
    );
    // In: cancelled, with its preview still held.
    let done = sending(&mut u, "done", 3);
    u.finished(done, Ok(file("done")), at(1));
    let draft = PreviewDraft {
        size_bytes: 1,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
    };
    u.add(
        UploadFor::Preview { of: done, draft },
        "p".into(),
        "preview".into(),
        1,
    );
    assert_eq!(u.remove(done), [UploadStep::Cancel(id("done"))]);
    assert!(u.list().is_empty());
}

#[test]
fn a_picture_is_put_to_use_once_in() {
    let mut u = Uploads::default();
    let of = PictureFor::Icon(id("team"));
    let icon = u.add(UploadFor::Picture(of), "/tmp/i".into(), "icon".into(), 10);
    assert_eq!(u.picture(of).map(|p| p.id), Some(icon));
    u.asked(icon, 1);
    u.replied(1, &begun("icon"), at(1));
    assert_eq!(
        u.finished(icon, Ok(file("icon")), at(2)),
        [UploadStep::Use(of, id("icon"))]
    );
    assert!(u.picture(of).is_none());
    // Signing out stops what is streaming.
    let cat = sending(&mut u, "cat", 2);
    assert_eq!(u.clear(), [UploadStep::Stop(cat)]);
    assert_eq!(u, Uploads::default());
}

#[test]
fn a_picture_the_server_wont_use_is_kept_to_try_again() {
    let mut u = Uploads::default();
    let icon = PictureFor::Icon(id("acme"));
    let (first, second): (CommandId, CommandId) = (7, 8);
    u.using(first, icon, id("pic"));
    assert!(u.use_replied(first, &Ok(Reply::Pong)), "it was the use");
    assert_eq!(u.unused(icon), None, "used");
    u.using(second, icon, id("pic"));
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "Not yours.").into();
    assert!(u.use_replied(second, &Err(refused)));
    assert!(!u.use_replied(second, &Ok(Reply::Pong)), "answered once");
    assert_eq!(u.unused(icon).map(|x| x.why.as_str()), Some("Not yours."));
    assert_eq!(u.use_again(icon), Some(id("pic")));
    assert_eq!(u.unused(icon), None);
    // A new picture for the same replaces one kept.
    u.using(first, icon, id("pic"));
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "No.").into();
    u.use_replied(first, &Err(refused));
    u.add(UploadFor::Picture(icon), "/p.png".into(), "icon".into(), 10);
    assert_eq!(u.unused(icon), None);
}

#[test]
fn only_the_last_files_sent_are_remembered() {
    let mut u = Uploads::default();
    for n in 0..=SENT_KEPT {
        let name = format!("f{n}");
        let up = sending(&mut u, &name, n as CommandId + 1);
        u.finished(up, Ok(file(&name)), at(1));
        u.sent(&[id(&name)]);
    }
    assert!(u.sent_file(id("f0")).is_none(), "the oldest went");
    assert!(u.sent_file(id(&format!("f{SENT_KEPT}"))).is_some());
    u.clear();
    assert!(u.sent_file(id(&format!("f{SENT_KEPT}"))).is_none());
}

#[test]
fn what_the_host_made_goes_once_its_file_is_sent_or_removed() {
    let gone = |path: &str| UploadStep::Discard(path.to_owned());
    let mut u = Uploads::default();
    // The person's own file, with a preview made of it.
    let own = sending(&mut u, "own", 1);
    u.show_as(own, "/made/preview".into());
    u.finished(own, Ok(file("own")), at(1));
    // One pasted: its file is the host's too.
    let pasted = sending(&mut u, "pasted", 2);
    u.made_here(pasted);
    u.show_as(pasted, "/made/other".into());
    u.finished(pasted, Ok(file("pasted")), at(1));
    let steps = u.sent(&[id("own"), id("pasted")]);
    assert_eq!(
        steps,
        [
            gone("/made/preview"),
            gone("/tmp/pasted"),
            gone("/made/other")
        ],
        "never the person's own"
    );
    // A file gone from the disk isn't remembered as one to show.
    assert!(u.sent_file(id("own")).is_some());
    assert!(u.sent_file(id("pasted")).is_none());

    let removed = sending(&mut u, "removed", 3);
    u.made_here(removed);
    assert_eq!(
        u.remove(removed),
        [
            UploadStep::Stop(removed),
            UploadStep::Cancel(id("removed")),
            gone("/tmp/removed")
        ]
    );
}
