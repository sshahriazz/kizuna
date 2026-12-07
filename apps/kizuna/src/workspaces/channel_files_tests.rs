//! A channel's files (slice 11.4) against a real PostgreSQL and SpiceDB,
//! with the files tests' team (an in-memory KEK and bucket).

use kizuna_contract_media::{self as media, FileKind};
use kizuna_contract_messaging as contract;
use uuid::Uuid;

use super::super::Error;
use super::super::files::tests::{Team, png};

fn pdf() -> Vec<u8> {
    let mut data = b"%PDF-1.7\n".to_vec();
    data.extend((0..1500).map(|i| (i % 251) as u8));
    data
}

fn mp4() -> Vec<u8> {
    let mut data = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2".to_vec();
    data.extend((0..2500).map(|i| (i % 251) as u8));
    data
}

impl Team {
    /// `who`'s file `name`, uploaded.
    async fn upload(&self, who: Uuid, name: &str, data: &[u8]) -> media::Attachment {
        let begun = self.begin(who, name, data.len() as u64).await.unwrap();
        self.put(&begun, data, 1000).await.unwrap()
    }

    /// `who`'s page of the channel's files.
    async fn files(
        &self,
        who: Uuid,
        kind: FileKind,
        before: &[u8],
        limit: u32,
    ) -> Result<media::ChannelFiles, Error> {
        self.w
            .fetch_channel_files(
                who,
                &media::FetchChannelFiles {
                    channel_id: self.general.clone(),
                    before_id: before.to_vec(),
                    kind: kind.into(),
                    limit,
                },
            )
            .await
    }
}

fn names(page: &media::ChannelFiles) -> Vec<String> {
    page.files
        .iter()
        .map(|f| f.file.as_ref().unwrap().filename.clone())
        .collect()
}

/// Sent files list newest first, each with its message, sender and time;
/// an unsent one doesn't, nor a deleted message's. Kinds filter by the
/// sniffed type, and pages follow one another to the end.
#[tokio::test]
async fn a_channel_lists_its_sent_files_newest_first() {
    let Some(t) = Team::new(4).await else {
        return;
    };
    let photo = t.upload(t.ada, "rail.png", &png()).await;
    let sent = t.send(t.ada, "The rail", &[&photo.id]).await.unwrap();
    let notes = t.upload(t.bo, "notes.pdf", &pdf()).await;
    let clip = t.upload(t.bo, "demo.mp4", &mp4()).await;
    t.send(t.bo, "Notes and the demo", &[&notes.id, &clip.id])
        .await
        .unwrap();
    let _unsent = t.upload(t.ada, "draft.pdf", &pdf()).await;

    let all = t.files(t.bo, FileKind::Any, &[], 0).await.unwrap();
    assert_eq!(names(&all), ["demo.mp4", "notes.pdf", "rail.png"]);
    assert!(all.next_before_id.is_empty());
    let first = all.files.last().unwrap();
    assert_eq!(first.message_id, sent.id);
    assert_eq!(first.author_id, t.ada.as_bytes().to_vec());
    assert_eq!(first.sent_at_ms, sent.created_at_ms);
    let file = first.file.as_ref().unwrap();
    assert_eq!(
        (file.content_type.as_str(), file.width, file.height),
        ("image/png", 3, 2)
    );
    assert_eq!(file.state(), media::AttachmentState::Ready);

    for (kind, want) in [
        (FileKind::Images, vec!["rail.png"]),
        (FileKind::Videos, vec!["demo.mp4"]),
        (FileKind::Audio, vec![]),
        (FileKind::Other, vec!["notes.pdf"]),
    ] {
        let page = t.files(t.ada, kind, &[], 0).await.unwrap();
        assert_eq!(names(&page), want, "{kind:?}");
    }

    // A page at a time.
    let mut seen = Vec::new();
    let mut before = Vec::new();
    loop {
        let page = t.files(t.ada, FileKind::Any, &before, 2).await.unwrap();
        seen.extend(names(&page));
        if page.next_before_id.is_empty() {
            break;
        }
        before = page.next_before_id;
    }
    assert_eq!(seen, ["demo.mp4", "notes.pdf", "rail.png"]);

    // A deleted message's files go with it.
    t.w.delete_message(
        t.ada,
        &contract::DeleteMessage {
            channel_id: t.general.clone(),
            message_id: sent.id.clone(),
        },
    )
    .await
    .unwrap();
    let after = t.files(t.bo, FileKind::Any, &[], 0).await.unwrap();
    assert_eq!(names(&after), ["demo.mp4", "notes.pdf"]);
}

/// Only those who may see the channel; a bad request is refused.
#[tokio::test]
async fn only_who_may_see_the_channel_lists_its_files() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let photo = t.upload(t.ada, "rail.png", &png()).await;
    t.send(t.ada, "The rail", &[&photo.id]).await.unwrap();
    let stranger = Uuid::now_v7();
    assert_eq!(
        t.files(stranger, FileKind::Any, &[], 0).await,
        Err(Error::Forbidden(contract::CANNOT_READ))
    );
    assert!(matches!(
        t.files(t.bo, FileKind::Any, &[], media::FILES_PAGE_MAX + 1)
            .await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        t.files(t.bo, FileKind::Any, b"short", 0).await,
        Err(Error::Invalid(_))
    ));
    let mut asked = media::FetchChannelFiles {
        channel_id: Uuid::now_v7().as_bytes().to_vec(),
        ..media::FetchChannelFiles::default()
    };
    assert_eq!(
        t.w.fetch_channel_files(t.ada, &asked).await,
        Err(Error::Forbidden(contract::CANNOT_READ))
    );
    asked.channel_id = b"bad".to_vec();
    assert!(matches!(
        t.w.fetch_channel_files(t.ada, &asked).await,
        Err(Error::Invalid(_))
    ));
}
