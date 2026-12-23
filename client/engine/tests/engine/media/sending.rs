//! Files sent with a message (F-C24), scripted: only files ready in the
//! channel's uploads go, checked first as the server checks them; with
//! files the words may be left out; they go on the wire as the send's
//! files and leave the uploads list as it is queued; Retry sends them again
//! under the same id.

use kizuna_client_core::backend::media::{AttachmentId, MediaFile, PreviewDraft, limits};
use kizuna_client_core::backend::messaging::limits::MALFORMED;
use kizuna_client_core::backend::{
    ApiError, ErrorCode, MessagingCommand, Refusal, SendOptions, messages,
};
use kizuna_client_engine::{
    Effect, Intent, MadePreview, MediaIntent, MessagingIntent, Outcome, Topic,
};

use super::{draft, file, media, streaming};
use crate::support::*;

/// `name` attached in #general and uploaded: ready to send.
fn ready(e: &mut Engine, script: &Script, name: &str, now: Moment) -> AttachmentId {
    let upload = streaming(e, script, name, now);
    e.handle(
        media(MediaIntent::UploadFinished {
            upload,
            result: Ok(file(name)),
        }),
        now,
    );
    e.poll(now);
    id(name)
}

fn with_files(files: Vec<AttachmentId>) -> SendOptions {
    SendOptions {
        files,
        ..SendOptions::default()
    }
}

/// `text` with `files` in #general.
fn send(text: &str, files: Vec<AttachmentId>) -> Intent {
    Intent::Messaging(MessagingIntent::Send {
        workspace: Some(id("team")),
        channel: ch("general"),
        text: text.into(),
        options: with_files(files),
        written_at_ms: 5,
    })
}

fn invalid(why: &str) -> Outcome {
    Outcome::Refused(Refusal::Invalid(why.into()))
}

#[test]
fn files_go_with_their_message_and_leave_the_uploads() {
    let (mut e, script) = signed_in();
    let general = ch("general");
    let cat = ready(&mut e, &script, "cat", at(1));
    let dog = ready(&mut e, &script, "dog", at(1));
    script.take_sent();

    // Checked first, as the server checks them: nothing goes.
    assert_eq!(
        e.handle(send(" ", vec![]), at(2)),
        invalid(messages::EMPTY_BODY)
    );
    assert_eq!(
        e.handle(send("", vec![id::<MediaFile>("nobody's")]), at(2)),
        invalid(limits::NOT_READY)
    );
    let many = (0..=limits::ATTACHMENTS_MAX)
        .map(|n| id(&format!("file-{n}")))
        .collect();
    assert_eq!(
        e.handle(send("", many), at(2)),
        invalid(limits::TOO_MANY_ATTACHMENTS)
    );
    assert_eq!(
        e.handle(send("", vec![cat, cat]), at(2)),
        invalid(MALFORMED)
    );
    assert!(script.take_sent().is_empty(), "nothing went");
    assert_eq!(e.uploads().ready_files(general).len(), 2);

    // Files alone are a message: no words.
    let Outcome::Posted(_) = e.handle(send(" ", vec![cat, dog]), at(2)) else {
        panic!("posted")
    };
    let sent = script.take_sent();
    let [(_, command)] = &sent[..] else {
        panic!("one send: {sent:?}")
    };
    assert_eq!(
        *command,
        Command::Messaging(MessagingCommand::SendMessage {
            channel: general,
            text: String::new(),
            options: with_files(vec![cat, dog]),
        })
    );
    let update = e.poll(at(2));
    assert!(
        update.topics.contains(&Topic::Uploads),
        "{:?}",
        update.topics
    );
    assert!(
        e.uploads().list().is_empty(),
        "the message carries them now"
    );
    // Gone from the uploads: they can't go again.
    assert_eq!(
        e.handle(send("", vec![cat]), at(3)),
        invalid(limits::NOT_READY)
    );
}

#[test]
fn a_file_still_uploading_does_not_go() {
    let (mut e, script) = signed_in();
    let cat = ready(&mut e, &script, "cat", at(1));
    streaming(&mut e, &script, "dog", at(1));
    script.take_sent();
    assert_eq!(
        e.handle(send("look", vec![cat, id("dog")]), at(2)),
        invalid(limits::NOT_READY)
    );
    assert!(script.take_sent().is_empty(), "nothing went");
    assert_eq!(e.uploads().list().len(), 2, "both still there");
}

#[test]
fn a_failed_send_with_files_is_retried_with_them_under_its_id() {
    let (mut e, script) = signed_in();
    let cat = ready(&mut e, &script, "cat", at(1));
    script.take_sent();
    let Outcome::Posted(local) = e.handle(send("", vec![cat]), at(2)) else {
        panic!("posted")
    };
    let first = script.take_sent();
    let [(went_as, _)] = first[..] else {
        panic!("one send: {first:?}")
    };
    e.poll(at(2));
    // Not retried by the policy: failed at once.
    script.say(Event::Reply(
        went_as,
        Err(ApiError::new(ErrorCode::Forbidden, "down").into()),
    ));
    e.poll(at(3));
    script.take_sent();

    assert_eq!(
        e.handle(Intent::RetryMessage { local }, at(4)),
        Outcome::Done
    );
    assert_eq!(script.take_sent(), first, "the same command, the same id");
}

#[test]
fn a_pasted_picture_and_its_preview_leave_the_disk_with_their_message() {
    let (mut e, script) = signed_in();
    let made = |source: &str, draft| MadePreview {
        source: source.into(),
        draft,
    };
    let paste = |preview| {
        media(MediaIntent::AttachFile {
            channel: ch("general"),
            source: "/made/pasted.png".into(),
            filename: "pasted.png".into(),
            size_bytes: 10,
            preview: Some(preview),
            made_here: true,
        })
    };
    let discarded = |e: &mut Engine| {
        let effects = e.poll(at(3)).effects.into_iter();
        let sources = effects.filter_map(|effect| match effect {
            Effect::DiscardFile { source } => Some(source),
            _ => None,
        });
        sources.collect::<Vec<_>>()
    };
    let attached = e.handle(paste(made("/made/preview.jpg", draft())), at(1));
    let Outcome::Attached(upload) = attached else {
        panic!("attached: {attached:?}")
    };
    assert!(discarded(&mut e).is_empty(), "waiting in the tray");
    e.handle(media(MediaIntent::RemoveUpload { upload }), at(2));
    assert_eq!(
        discarded(&mut e),
        ["/made/pasted.png", "/made/preview.jpg"],
        "its tile removed"
    );
    script.take_sent();

    // A preview that breaks the contract's rules is left out, and doesn't stay either.
    let broken = PreviewDraft {
        size_bytes: 0,
        ..draft()
    };
    assert!(broken.check().is_err());
    e.handle(paste(made("/made/broken.jpg", broken)), at(2));
    assert_eq!(discarded(&mut e), ["/made/broken.jpg"]);
}
