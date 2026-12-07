//! Previews (slice 11.2) against a real PostgreSQL and SpiceDB, with the
//! files tests' team (an in-memory KEK and bucket).

use kizuna_contract_media::{self as media, MediaErrorCode};
use kizuna_contract_messaging as contract;
use uuid::Uuid;

use super::super::Error;
use super::super::files::tests::Team;

/// A PNG's header saying `w` × `h`, and some bytes.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend(w.to_be_bytes());
    data.extend(h.to_be_bytes());
    data.extend(b"\x08\x02\0\0\0");
    data.extend((0..2000).map(|i| (i % 251) as u8));
    data
}

/// An MP4's first bytes (no size in them).
fn mp4() -> Vec<u8> {
    let mut data = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2".to_vec();
    data.extend((0..4000).map(|i| (i % 251) as u8));
    data
}

const HASH: &str = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";

fn asked(of: &[u8], data: &[u8]) -> media::BeginPreview {
    media::BeginPreview {
        attachment_id: of.to_vec(),
        size_bytes: data.len() as u64,
        blurhash: HASH.into(),
        ..media::BeginPreview::default()
    }
}

impl Team {
    /// Ada's preview `data` of `of`, begun as `ask` says and uploaded.
    async fn preview(
        &self,
        ask: &media::BeginPreview,
        data: &[u8],
    ) -> Result<media::Attachment, media::MediaError> {
        let begun = self.w.begin_preview(self.ada, ask).await.unwrap();
        self.put(&begun, data, 700).await
    }

    /// `who`'s view of the channel's newest message's first file.
    async fn newest_file(&self, who: Uuid) -> contract::Attachment {
        let page = self
            .w
            .fetch_history(
                who,
                &contract::FetchHistory {
                    channel_id: self.general.clone(),
                    ..contract::FetchHistory::default()
                },
            )
            .await
            .unwrap();
        page.messages.last().unwrap().attachments[0].clone()
    }
}

/// Ada's app makes a picture's preview; it goes up as a small file, goes
/// on her message with the picture, and Bo reads it as he reads files;
/// someone outside can't. It can't be sent by itself, the picture can't
/// get another once sent, and deleting the message takes it too.
#[tokio::test]
async fn a_preview_goes_with_its_file() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let photo = t.file("photo.png", &png(1200, 900)).await;
    let small = png(640, 480);
    let preview = t.preview(&asked(&photo.id, &small), &small).await.unwrap();
    assert_eq!(preview.preview_of, photo.id);
    assert_eq!(preview.state(), media::AttachmentState::Ready);
    assert_eq!((preview.width, preview.height), (640, 480));
    // Not a file to send by itself.
    assert!(matches!(
        t.send(t.ada, "", &[&preview.id]).await,
        Err(Error::Invalid(why)) if why == media::NOT_READY
    ));

    let sent = t.send(t.ada, "look", &[&photo.id]).await.unwrap();
    let shown = &sent.attachments[0];
    let p = shown.preview.as_ref().expect("a preview");
    assert_eq!(p.id, preview.id);
    assert_eq!(
        (p.content_type.as_str(), p.width, p.height),
        ("image/png", 640, 480)
    );
    assert_eq!(shown.blurhash, HASH);
    assert_eq!(t.newest_file(t.bo).await, *shown);
    assert_eq!(t.read(t.bo, &preview.id).await.unwrap(), small);
    assert_eq!(
        t.read(Uuid::now_v7(), &preview.id).await,
        Err("refused".into())
    );
    // Sent: no other preview.
    assert!(matches!(
        t.w.begin_preview(t.ada, &asked(&photo.id, &small)).await,
        Err(Error::Forbidden(why)) if why == media::CANNOT_PREVIEW
    ));

    // Deleted with its message.
    t.w.delete_message(
        t.ada,
        &contract::DeleteMessage {
            channel_id: t.general.clone(),
            message_id: sent.id.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(t.read(t.ada, &preview.id).await, Err("refused".into()));
    t.world.finish().await;
}

/// A preview that doesn't fit its file is refused and nothing is kept:
/// the file shows without one ("preview unavailable"). Only the uploader's
/// own image or video may have one; the size, length and BlurHash are
/// checked by shape. A video's size comes from its sender's app.
#[tokio::test]
async fn previews_that_dont_fit_are_refused() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let photo = t.file("photo.png", &png(1200, 900)).await;
    let square = png(640, 640);
    let bad = |e: Result<media::UploadBegun, Error>| matches!(e, Err(Error::Invalid(why)) if why == media::BAD_PREVIEW);
    let mut ask = asked(&photo.id, &square);
    ask.blurhash = "not a hash".into();
    assert!(bad(t.w.begin_preview(t.ada, &ask).await));
    ask = asked(&photo.id, &square);
    ask.size_bytes = media::PREVIEW_SIZE_MAX + 1;
    assert!(bad(t.w.begin_preview(t.ada, &ask).await));
    ask = asked(&photo.id, &square);
    ask.duration_ms = media::DURATION_MAX_MS + 1;
    assert!(bad(t.w.begin_preview(t.ada, &ask).await));
    assert!(matches!(
        t.w.begin_preview(t.bo, &asked(&photo.id, &square)).await,
        Err(Error::Forbidden(why)) if why == media::CANNOT_PREVIEW
    ));
    let notes = t.file("notes.txt", b"just words").await;
    assert!(matches!(
        t.w.begin_preview(t.ada, &asked(&notes.id, &square)).await,
        Err(Error::Forbidden(why)) if why == media::CANNOT_PREVIEW
    ));

    // The wrong shape: refused as a program would be, nothing kept.
    let refused = t
        .preview(&asked(&photo.id, &square), &square)
        .await
        .unwrap_err();
    assert_eq!(refused.code, MediaErrorCode::NotAllowed);
    assert_eq!(refused.message, media::BAD_PREVIEW);
    let sent = t.send(t.ada, "", &[&photo.id]).await.unwrap();
    assert_eq!(sent.attachments[0].preview, None);
    assert_eq!(sent.attachments[0].blurhash, HASH, "said when begun");

    // A video: its size from the app, then a frame of its shape.
    let clip = t.file("clip.mp4", &mp4()).await;
    assert_eq!(clip.content_type, "video/mp4");
    let frame = png(640, 360);
    assert!(bad(t
        .w
        .begin_preview(t.ada, &asked(&clip.id, &frame))
        .await));
    let mut ask = asked(&clip.id, &frame);
    (ask.width, ask.height, ask.duration_ms) = (1920, 1080, 61_500);
    t.preview(&ask, &frame).await.unwrap();
    let sent = t.send(t.ada, "", &[&clip.id]).await.unwrap();
    let shown = &sent.attachments[0];
    assert_eq!(
        (shown.width, shown.height, shown.duration_ms),
        (1920, 1080, 61_500)
    );
    assert_eq!(shown.preview.as_ref().map(|p| p.width), Some(640));
    t.world.finish().await;
}
