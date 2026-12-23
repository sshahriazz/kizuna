//! Media (C24), scripted: attaching files and their previews, the host's
//! streams, going again, removing, and new pictures; download links and a
//! channel's files (`files`); files sent with a message (`sending`). Each
//! intent sends the command spelled out here, checked first by the
//! contract's rules; each answer marks exactly the topics whose state it
//! changed.

use kizuna_client_core::backend::media::{
    FileState, MediaErrorCode, MediaFile, PictureFor, PictureSpec, PreviewDraft, TransferFailure,
    UploadTicket, limits, upload_path,
};
use kizuna_client_core::backend::{
    BackendError, MediaCommand, MediaReply, ProfilePatch, Refusal, Reply,
};
use kizuna_client_engine::{Effect, Intent, MadePreview, MediaIntent, Outcome, Topic};
use kizuna_client_store::{UploadId, UploadState};

use crate::support::*;

mod files;
mod saves;
mod sending;

fn media(intent: MediaIntent) -> Intent {
    Intent::Media(intent)
}

fn answer(r: MediaReply) -> Result<Reply, BackendError> {
    Ok(Reply::Media(r))
}

fn ticket(file: &str) -> UploadTicket {
    UploadTicket {
        file: id(file),
        path: upload_path(id(file)),
        token: "secret".into(),
        expires_at_ms: 1,
    }
}

/// A picture's file, uploaded.
pub(crate) fn file(name: &str) -> MediaFile {
    MediaFile {
        id: id(name),
        channel: Some(ch("general")),
        state: FileState::Ready,
        filename: format!("{name}.png"),
        content_type: "image/png".into(),
        size_bytes: 10,
        width: 640,
        height: 480,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    }
}

fn attach(name: &str, preview: Option<MadePreview>) -> Intent {
    media(MediaIntent::AttachFile {
        channel: ch("general"),
        source: format!("/tmp/{name}.png"),
        filename: format!(" {name}.png "),
        size_bytes: 10,
        preview,
        made_here: false,
    })
}

fn draft() -> PreviewDraft {
    PreviewDraft {
        size_bytes: 900,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
    }
}

/// The commands sent since last asked, without their ids.
fn sent(script: &Script) -> Vec<Command> {
    script.take_sent().into_iter().map(|(_, c)| c).collect()
}

/// The one command sent since last asked.
fn sent_one(script: &Script) -> (CommandId, Command) {
    let sent = script.take_sent();
    let [one] = &sent[..] else {
        panic!("one command, got {sent:?}")
    };
    one.clone()
}

/// Attached `name` at `now` and begun as `ticket(name)`: its upload, the
/// host told to stream it.
fn streaming(e: &mut Engine, script: &Script, name: &str, now: Moment) -> UploadId {
    let Outcome::Attached(upload) = e.handle(attach(name, None), now) else {
        panic!("attached")
    };
    let (begin, _) = sent_one(script);
    script.say(Event::Reply(
        begin,
        answer(MediaReply::UploadBegun(ticket(name))),
    ));
    let update = e.poll(now);
    assert_eq!(
        update.effects,
        [Effect::Upload {
            upload,
            source: format!("/tmp/{name}.png"),
            ticket: ticket(name),
            size_bytes: 10,
        }]
    );
    upload
}

fn failure(code: MediaErrorCode, retry_after: Option<Duration>) -> TransferFailure {
    TransferFailure {
        code: Some(code),
        message: "Try again.".into(),
        retry_after,
    }
}

#[test]
fn a_file_is_checked_begun_streamed_and_ready_to_send() {
    let (mut e, script) = signed_in();
    let Outcome::Attached(upload) = e.handle(attach("cat", None), at(1)) else {
        panic!("attached")
    };
    let (begin, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Media(MediaCommand::BeginUpload {
            channel: ch("general"),
            filename: "cat.png".into(),
            size_bytes: 10,
        })
    );
    assert_eq!(e.poll(at(1)).topics, [Topic::Outbox, Topic::Uploads]);
    script.say(Event::Reply(
        begin,
        answer(MediaReply::UploadBegun(ticket("cat"))),
    ));
    let update = e.poll(at(2));
    assert_eq!(update.topics, [Topic::Outbox, Topic::Uploads]);
    assert!(matches!(update.effects[..], [Effect::Upload { .. }]));
    assert!(
        !format!("{:?}", update.effects).contains("secret"),
        "the token never shows"
    );

    let progress = MediaIntent::UploadProgress { upload, sent: 5 };
    assert_eq!(e.handle(media(progress.clone()), at(3)), Outcome::Done);
    assert_eq!(e.handle(media(progress), at(3)), Outcome::Unchanged);
    assert_eq!(e.poll(at(3)).topics, [Topic::Uploads]);
    let done = MediaIntent::UploadFinished {
        upload,
        result: Ok(file("cat")),
    };
    e.handle(media(done), at(4));
    assert_eq!(e.poll(at(4)).topics, [Topic::Uploads]);
    assert_eq!(
        e.uploads().ready_files(ch("general")),
        [id::<MediaFile>("cat")]
    );
    assert!(e.uploads().settled(ch("general")));
    assert!(sent(&script).is_empty());
}

#[test]
fn attaching_is_refused_where_the_server_would_refuse_it() {
    let (mut e, script) = signed_in();
    let refused = |why: &str| Outcome::Refused(Refusal::Invalid(why.into()));
    let named = |filename: &str, size_bytes| {
        media(MediaIntent::AttachFile {
            channel: ch("general"),
            source: "/tmp/x".into(),
            filename: filename.into(),
            size_bytes,
            preview: None,
            made_here: false,
        })
    };
    assert_eq!(
        e.handle(named(" .. ", 1), at(1)),
        refused(limits::BAD_FILENAME)
    );
    assert_eq!(
        e.handle(named("big.bin", limits::SIZE_MAX + 1), at(1)),
        refused(limits::TOO_LARGE)
    );
    for n in 0..limits::ATTACHMENTS_MAX {
        let outcome = e.handle(named(&format!("{n}.txt"), 1), at(1));
        assert!(matches!(outcome, Outcome::Attached(_)), "{outcome:?}");
    }
    assert_eq!(
        e.handle(named("one-more.txt", 1), at(1)),
        refused(limits::TOO_MANY_ATTACHMENTS)
    );
    assert_eq!(sent(&script).len(), limits::ATTACHMENTS_MAX);

    // Nobody signed in; the simulation, which has no upload endpoint.
    let (mut out, _) = signed_out();
    assert_eq!(
        out.handle(named("a.txt", 1), at(1)),
        Outcome::Refused(Refusal::NotSignedIn)
    );
    let (mut sample, _) = engine_in(connected(), Mode::Sample);
    assert_eq!(
        sample.handle(named("a.txt", 1), at(1)),
        refused(limits::CANT_UPLOAD_NOW)
    );
    let picture = media(MediaIntent::SetPicture {
        of: PictureFor::Avatar,
        source: "/tmp/a".into(),
        size_bytes: limits::PICTURE_SIZE_MAX + 1,
    });
    assert_eq!(e.handle(picture, at(1)), refused(limits::BAD_PICTURE));
}

#[test]
fn a_busy_server_gets_the_same_ticket_at_its_wake_a_spent_one_a_new_begin() {
    let (mut e, script) = signed_in();
    let cat = streaming(&mut e, &script, "cat", at(1));
    let busy = failure(MediaErrorCode::Busy, Some(Duration::from_secs(2)));
    e.handle(
        media(MediaIntent::UploadFinished {
            upload: cat,
            result: Err(busy),
        }),
        at(10),
    );
    let update = e.poll(at(10));
    assert_eq!(update.next_wake, Some(at(2010)));
    assert!(update.effects.is_empty());
    let update = e.poll(at(2010));
    assert!(matches!(update.effects[..], [Effect::Upload { upload, .. }] if upload == cat));
    assert!(sent(&script).is_empty(), "the same ticket: nothing begun");

    let expired = failure(MediaErrorCode::Expired, None);
    e.handle(
        media(MediaIntent::UploadFinished {
            upload: cat,
            result: Err(expired),
        }),
        at(2020),
    );
    let commands = sent(&script);
    assert_eq!(commands.len(), 2, "{commands:?}");
    assert_eq!(
        commands[0],
        Command::Media(MediaCommand::CancelUpload { file: id("cat") })
    );
    assert!(matches!(
        commands[1],
        Command::Media(MediaCommand::BeginUpload { .. })
    ));
    assert_eq!(e.poll(at(2020)).topics, [Topic::Outbox, Topic::Uploads]);
}

#[test]
fn a_preview_goes_up_once_its_file_is_in() {
    let (mut e, script) = signed_in();
    let made = MadePreview {
        source: "/tmp/thumb.webp".into(),
        draft: draft(),
    };
    let Outcome::Attached(photo) = e.handle(attach("photo", Some(made)), at(1)) else {
        panic!("attached")
    };
    let (begin, _) = sent_one(&script);
    script.say(Event::Reply(
        begin,
        answer(MediaReply::UploadBegun(ticket("photo"))),
    ));
    e.poll(at(1));
    let done = MediaIntent::UploadFinished {
        upload: photo,
        result: Ok(file("photo")),
    };
    e.handle(media(done), at(2));
    let (begin, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Media(MediaCommand::BeginPreview(draft().of(id("photo"))))
    );
    assert!(
        !e.uploads().settled(ch("general")),
        "its preview is on its way"
    );
    script.say(Event::Reply(
        begin,
        answer(MediaReply::UploadBegun(ticket("thumb"))),
    ));
    let update = e.poll(at(3));
    let [Effect::Upload { upload, source, .. }] = &update.effects[..] else {
        panic!("{:?}", update.effects)
    };
    assert_eq!(source, "/tmp/thumb.webp");
    let thumb = MediaFile {
        preview_of: Some(id("photo")),
        width: 320,
        height: 240,
        ..file("thumb")
    };
    let done = MediaIntent::UploadFinished {
        upload: *upload,
        result: Ok(thumb),
    };
    e.handle(media(done), at(4));
    let shown = e.uploads().get(photo).map(|u| &u.state);
    let Some(UploadState::Ready(f)) = shown else {
        panic!("{shown:?}")
    };
    assert_eq!(f.preview.as_ref().map(|p| p.id), Some(id("thumb")));
    assert!(e.uploads().settled(ch("general")));
}

#[test]
fn removing_an_upload_stops_its_stream_and_cancels_it() {
    let (mut e, script) = signed_in();
    let cat = streaming(&mut e, &script, "cat", at(1));
    assert_eq!(
        e.handle(media(MediaIntent::RemoveUpload { upload: cat }), at(2)),
        Outcome::Done
    );
    assert_eq!(
        sent(&script),
        [Command::Media(MediaCommand::CancelUpload {
            file: id("cat")
        })]
    );
    let update = e.poll(at(2));
    assert_eq!(update.effects, [Effect::StopUpload { upload: cat }]);
    assert_eq!(update.topics, [Topic::Outbox, Topic::Uploads]);
    assert_eq!(
        e.handle(media(MediaIntent::RemoveUpload { upload: cat }), at(3)),
        Outcome::Unchanged
    );

    // Signing out stops what is streaming.
    let dog = streaming(&mut e, &script, "dog", at(4));
    e.handle(Intent::SignOut, at(5));
    let update = e.poll(at(5));
    assert!(update.effects.contains(&Effect::StopUpload { upload: dog }));
    assert!(e.uploads().list().is_empty());
}

#[test]
fn a_new_picture_goes_on_the_profile_once_uploaded() {
    let (mut e, script) = signed_in();
    let picture = media(MediaIntent::SetPicture {
        of: PictureFor::Avatar,
        source: "/tmp/me.webp".into(),
        size_bytes: 2048,
    });
    let Outcome::Attached(avatar) = e.handle(picture, at(1)) else {
        panic!("attached")
    };
    let (begin, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Media(MediaCommand::BeginPicture(PictureSpec {
            of: PictureFor::Avatar,
            size_bytes: 2048,
        }))
    );
    script.say(Event::Reply(
        begin,
        answer(MediaReply::UploadBegun(ticket("me"))),
    ));
    e.poll(at(1));
    let me = MediaFile {
        channel: None,
        picture: Some(kizuna_client_core::backend::media::PictureKind::Avatar),
        ..file("me")
    };
    e.handle(
        media(MediaIntent::UploadFinished {
            upload: avatar,
            result: Ok(me),
        }),
        at(2),
    );
    assert_eq!(
        sent(&script),
        [Command::Identity(
            kizuna_client_core::backend::IdentityCommand::UpdateProfile(ProfilePatch::picture(
                Some(id("me"))
            ))
        )]
    );
    assert!(e.uploads().list().is_empty());
}

#[test]
fn a_picture_the_server_wont_use_is_said_and_tried_again() {
    let (mut e, script) = signed_in();
    let icon = PictureFor::Icon(id("acme"));
    let picture = media(MediaIntent::SetPicture {
        of: icon,
        source: "/tmp/icon.png".into(),
        size_bytes: 2048,
    });
    let Outcome::Attached(upload) = e.handle(picture, at(1)) else {
        panic!("attached")
    };
    let (begin, _) = sent_one(&script);
    script.say(Event::Reply(
        begin,
        answer(MediaReply::UploadBegun(ticket("icon"))),
    ));
    e.poll(at(1));
    e.handle(
        media(MediaIntent::UploadFinished {
            upload,
            result: Ok(MediaFile {
                channel: None,
                ..file("icon")
            }),
        }),
        at(2),
    );
    let (used, _) = sent_one(&script);
    assert_eq!(
        e.uploads().putting(icon),
        Some(id("icon")),
        "being put to use"
    );
    e.poll(at(2));
    let refused = kizuna_client_core::backend::ApiError::new(
        kizuna_client_core::backend::ErrorCode::Forbidden,
        "Only people who can manage the workspace can change it.",
    );
    script.say(Event::Reply(used, Err(refused.clone().into())));
    assert!(e.poll(at(3)).topics.contains(&Topic::Uploads));
    assert_eq!(
        e.uploads().unused(icon).map(|u| u.why.as_str()),
        Some("Only people who can manage the workspace can change it.")
    );
    let again = media(MediaIntent::UsePictureAgain { of: icon });
    assert_eq!(e.handle(again.clone(), at(4)), Outcome::Done);
    let (used, command) = sent_one(&script);
    assert_eq!(
        command,
        Command::Directory(
            kizuna_client_core::backend::DirectoryCommand::UpdateWorkspace(
                kizuna_client_core::backend::WorkspaceChange::icon(id("acme"), Some(id("icon")))
            )
        )
    );
    assert_eq!(e.uploads().unused(icon), None);
    assert_eq!(e.handle(again.clone(), at(5)), Outcome::Unchanged);

    // Refused again, then dropped (Remove picture): it can't come back.
    script.say(Event::Reply(used, Err(refused.into())));
    e.poll(at(6));
    assert_eq!(e.uploads().putting(icon), None, "answered");
    assert!(e.uploads().unused(icon).is_some());
    let forget = media(MediaIntent::ForgetUnusedPicture { of: icon });
    assert_eq!(e.handle(forget.clone(), at(7)), Outcome::Done);
    assert_eq!(e.uploads().unused(icon), None);
    assert_eq!(e.handle(again, at(8)), Outcome::Unchanged);
    assert_eq!(e.handle(forget, at(9)), Outcome::Unchanged);
}
