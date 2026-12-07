//! Files (slice 11.1) against a real PostgreSQL and SpiceDB, as the
//! workspace tests, with an in-memory KEK for OpenBao Transit and an
//! in-memory bucket for SeaweedFS.

use std::sync::Arc;

use bytes::Bytes;
use futures_util::TryStreamExt as _;
use kizuna_contract_directory as directory;
use kizuna_contract_media::{self as media, MediaErrorCode};
use kizuna_contract_messaging as contract;
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use kizuna_module_media::Blobs;
use kizuna_module_media::scan::NoScanner;
use uuid::Uuid;

use super::super::messages::bytes;
use super::super::tests::{World, join, service};
use super::super::{Error, Workspaces};
use super::Files;

/// A team with Ada (its owner) and Bo, files kept in memory.
pub(in crate::workspaces) struct Team {
    pub world: World,
    pub access: kizuna_module_access::Access,
    pub w: Workspaces,
    pub ada: Uuid,
    pub bo: Uuid,
    pub workspace: Vec<u8>,
    pub general: Vec<u8>,
    /// The KEK its keys are wrapped with (a fresh `Keys` reads them).
    pub kek: Arc<dyn Kek>,
}

/// `who` signed in once: a person with a profile.
pub(in crate::workspaces) async fn signed_in(w: &Workspaces, who: &str) -> Uuid {
    let device = kizuna_contract_identity::DeviceInfo {
        name: "Test Mac".into(),
        platform: kizuna_contract_identity::Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: None,
    };
    let s = w
        .identity
        .exchange(&format!("fake:{who}:{who}@example.com"), &device)
        .await
        .unwrap();
    Uuid::parse_str(&s.principal.id).unwrap()
}

impl Team {
    pub async fn new(uploads_at_once: usize) -> Option<Self> {
        Self::with_blobs(uploads_at_once, Blobs::in_memory()).await
    }

    /// The same, keeping files in `blobs` (to look at them).
    pub async fn with_blobs(uploads_at_once: usize, blobs: Blobs) -> Option<Self> {
        let world = World::new().await?;
        let access = world.access().await;
        let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
        let w = service(&world, &access)
            .with_keys(Some(Keys::new(
                world.pool.clone(),
                kek.clone(),
                KeyCacheConfig::default(),
            )))
            .with_files(Some(Files::new(
                blobs,
                Arc::new(NoScanner),
                uploads_at_once,
            )));
        // Signed in, so they have profiles (3.4).
        let (ada, bo) = (signed_in(&w, "ada").await, signed_in(&w, "bo").await);
        let made = w.create(ada, "Studio", directory::Kind::Team).await.ok()?;
        join(&w, &access, &made, &[bo]).await;
        let general = made.default_channel.as_ref()?.id.clone();
        Some(Self {
            world,
            access,
            w,
            ada,
            bo,
            workspace: made.id.clone(),
            general,
            kek,
        })
    }

    pub async fn begin(
        &self,
        who: Uuid,
        name: &str,
        size: u64,
    ) -> Result<media::UploadBegun, Error> {
        self.w
            .begin_upload(
                who,
                &media::BeginUpload {
                    channel_id: self.general.clone(),
                    filename: name.into(),
                    size_bytes: size,
                },
            )
            .await
    }

    /// Uploads `data` for `begun`, in pieces of `step` bytes.
    pub async fn put(
        &self,
        begun: &media::UploadBegun,
        data: &[u8],
        step: usize,
    ) -> Result<media::Attachment, media::MediaError> {
        let id = Uuid::from_slice(&begun.attachment_id).unwrap_or_default();
        let parts: Vec<Result<Bytes, std::convert::Infallible>> = data
            .chunks(step.max(1))
            .map(|c| Ok(Bytes::copy_from_slice(c)))
            .collect();
        self.w
            .upload(id, &begun.upload_token, futures_util::stream::iter(parts))
            .await
    }

    /// Begins and uploads `data` as Ada's `name`.
    pub async fn file(&self, name: &str, data: &[u8]) -> media::Attachment {
        let begun = self.begin(self.ada, name, data.len() as u64).await.unwrap();
        self.put(&begun, data, 1000).await.unwrap()
    }

    pub async fn send(
        &self,
        who: Uuid,
        text: &str,
        files: &[&[u8]],
    ) -> Result<contract::ChatMessage, Error> {
        self.w
            .send_message(
                who,
                &contract::SendMessage {
                    channel_id: self.general.clone(),
                    body: Some(contract::Body {
                        text: text.into(),
                        rich: None,
                    }),
                    reply_to_id: Vec::new(),
                    attachment_ids: files.iter().map(|f| f.to_vec()).collect(),
                    also_to_channel: false,
                    new_post: None,
                },
            )
            .await
            .map(|p| p.message)
    }

    /// `who`'s download of `id`, read whole.
    pub async fn read(&self, who: Uuid, id: &[u8]) -> Result<Vec<u8>, String> {
        let links = self
            .w
            .authorize_downloads(
                who,
                &media::AuthorizeDownloads {
                    attachment_ids: vec![id.to_vec()],
                },
            )
            .await
            .map_err(|e| e.to_string())?;
        let link = links.links.first().ok_or("refused")?;
        let token = link.path.split("token=").nth(1).ok_or("no token")?;
        let file = self
            .w
            .download(Uuid::from_slice(id).unwrap_or_default(), token)
            .await
            .map_err(|e| e.message)?;
        let parts: Vec<Bytes> = file.body.try_collect().await.map_err(|e| e.to_string())?;
        Ok(parts.concat())
    }
}

/// A 3×2 PNG's header and some bytes.
pub(in crate::workspaces) fn png() -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0".to_vec();
    data.extend((0..3000).map(|i| (i % 251) as u8));
    data
}

/// Ada uploads a picture: it's typed by its bytes and measured; she sends
/// it with no words; Bo reads it in history with its name and downloads
/// the same bytes; someone outside is refused. A file sent once can't be
/// sent again, nor one still uploading, and a refused send writes
/// nothing.
#[tokio::test]
async fn a_file_goes_up_is_sent_and_read_back() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let data = png();
    let file = t.file("cat 🐈.png", &data).await;
    assert_eq!(
        (
            file.state(),
            file.content_type.as_str(),
            file.width,
            file.height
        ),
        (media::AttachmentState::Ready, "image/png", 3, 2)
    );
    assert_eq!(
        (file.filename.as_str(), file.size_bytes),
        ("cat 🐈.png", data.len() as u64)
    );

    // Not hers to send, or not ready: refused, and nothing is written.
    let pending = t.begin(t.ada, "later.txt", 5).await.unwrap();
    assert!(matches!(
        t.send(t.bo, "", &[&file.id]).await,
        Err(Error::Invalid(why)) if why == media::NOT_READY
    ));
    assert!(matches!(
        t.send(t.ada, "both", &[&file.id, &pending.attachment_id]).await,
        Err(Error::Invalid(why)) if why == media::NOT_READY
    ));
    // Words are needed without files.
    assert!(matches!(
        t.send(t.ada, " ", &[]).await,
        Err(Error::Invalid(_))
    ));

    let sent = t.send(t.ada, "", &[&file.id]).await.unwrap();
    assert_eq!(sent.body.as_ref().unwrap().text, "");
    assert_eq!(sent.attachments.len(), 1);
    assert_eq!(sent.attachments[0].filename, "cat 🐈.png");
    assert!(matches!(
        t.send(t.ada, "again", &[&file.id]).await,
        Err(Error::Invalid(why)) if why == media::NOT_READY
    ));

    // Bo reads it: in history with its name, size and kind.
    let page =
        t.w.fetch_history(
            t.bo,
            &contract::FetchHistory {
                channel_id: t.general.clone(),
                ..contract::FetchHistory::default()
            },
        )
        .await
        .unwrap();
    let shown = page.messages.iter().find(|m| m.id == sent.id).unwrap();
    assert_eq!(shown.attachments, sent.attachments);
    assert_eq!(
        (
            shown.attachments[0].content_type.as_str(),
            shown.attachments[0].size_bytes
        ),
        ("image/png", data.len() as u64)
    );
    assert_eq!(t.read(t.bo, &file.id).await.unwrap(), data);

    // Someone outside: refused, as for no such file.
    let stranger = Uuid::now_v7();
    let links =
        t.w.authorize_downloads(
            stranger,
            &media::AuthorizeDownloads {
                attachment_ids: vec![file.id.clone(), bytes(Uuid::now_v7())],
            },
        )
        .await
        .unwrap();
    assert!(links.links.is_empty());
    assert_eq!(links.refused.len(), 2);
    // Bo can't see Ada's unsent upload; she can.
    let draft = t.file("draft.txt", b"not yet").await;
    assert_eq!(t.read(t.bo, &draft.id).await, Err("refused".into()));
    assert_eq!(t.read(t.ada, &draft.id).await.unwrap(), b"not yet");
    // Someone outside can't begin an upload here either.
    assert!(matches!(
        t.begin(stranger, "x.txt", 1).await,
        Err(Error::Forbidden(media::CANNOT_ATTACH))
    ));
    t.world.finish().await;
}

/// Refused before anything is stored: a bad name, too large; a program
/// (by its bytes, whatever its name); more or fewer bytes than begun with.
/// A token works once. Cancelling is the uploader's, for unsent files.
#[tokio::test]
async fn uploads_are_checked_and_tokens_work_once() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    assert!(matches!(
        t.begin(t.ada, "..", 1).await,
        Err(Error::Invalid(why)) if why == media::BAD_FILENAME
    ));
    assert!(matches!(
        t.begin(t.ada, "big.bin", media::SIZE_MAX + 1).await,
        Err(Error::Invalid(why)) if why == media::TOO_LARGE
    ));

    let program = b"MZ\x90\0this is a program".to_vec();
    let begun = t
        .begin(t.ada, "photo.jpg", program.len() as u64)
        .await
        .unwrap();
    assert_eq!(
        t.put(&begun, &program, 4).await.unwrap_err().code,
        MediaErrorCode::NotAllowed
    );
    // The token went with it.
    assert_eq!(
        t.put(&begun, b"hello", 5).await.unwrap_err().code,
        MediaErrorCode::Expired
    );

    let long = t.begin(t.ada, "a.txt", 3).await.unwrap();
    assert_eq!(
        t.put(&long, b"four", 2).await.unwrap_err().code,
        MediaErrorCode::TooLarge
    );
    let short = t.begin(t.ada, "b.txt", 10).await.unwrap();
    assert_eq!(
        t.put(&short, b"four", 2).await.unwrap_err().code,
        MediaErrorCode::Incomplete
    );
    // Failed ones never attach.
    assert!(t.send(t.ada, "x", &[&short.attachment_id]).await.is_err());

    // Cancel: not Bo's; Ada's goes; a sent one can't.
    let file = t.file("c.txt", b"cancel me").await;
    let cancel = |id: &[u8]| media::CancelUpload {
        attachment_id: id.to_vec(),
    };
    assert!(matches!(
        t.w.cancel_upload(t.bo, &cancel(&file.id)).await,
        Err(Error::Forbidden(media::CANT_CANCEL))
    ));
    let gone = t.w.cancel_upload(t.ada, &cancel(&file.id)).await.unwrap();
    assert_eq!(gone.state(), media::AttachmentState::Deleted);
    assert_eq!(gone.filename, "c.txt");
    assert!(t.send(t.ada, "x", &[&file.id]).await.is_err());
    let sent = t.file("d.txt", b"sent").await;
    t.send(t.ada, "here", &[&sent.id]).await.unwrap();
    assert!(matches!(
        t.w.cancel_upload(t.ada, &cancel(&sent.id)).await,
        Err(Error::Forbidden(media::CANT_CANCEL))
    ));
    t.world.finish().await;
}
