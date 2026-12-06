//! A file's bytes (slice 11.1): large files go up in parts and come back
//! whole; stored bytes that were altered don't come back; a node takes
//! only so many uploads at once.

use std::convert::Infallible;

use bytes::Bytes;
use futures_util::TryStreamExt as _;
use kizuna_contract_media::{self as media, MediaErrorCode};
use kizuna_module_media::Blobs;
use kizuna_module_media::pieces::{CHUNK, OVERHEAD};
use uuid::Uuid;

use super::super::files::tests::Team;

/// Bigger than a part (5 MiB): a multipart upload of many chunks, read
/// back the same, its hash kept.
#[tokio::test]
async fn a_large_file_round_trips() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    let data: Vec<u8> = (0..6 * 1024 * 1024 + 123)
        .map(|i| (i * 7 % 256) as u8)
        .collect();
    let begun = t.begin(t.ada, "big.bin", data.len() as u64).await.unwrap();
    let file = t.put(&begun, &data, 100_000).await.unwrap();
    assert_eq!(file.content_type, "application/octet-stream");
    assert_eq!(t.read(t.ada, &file.id).await.unwrap(), data);
    let id = Uuid::from_slice(&file.id).unwrap();
    let row = t.w.media.get(&[id]).await.unwrap().remove(0);
    let sha = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &data);
    assert_eq!(row.sha256.as_deref(), Some(sha.as_ref()));
    t.world.finish().await;
}

/// One byte changed in storage: the stream stops at that chunk with an
/// error, never handing out bytes that don't open.
#[tokio::test]
async fn altered_bytes_dont_come_back() {
    let blobs = Blobs::in_memory();
    let Some(t) = Team::with_blobs(2, blobs.clone()).await else {
        return;
    };
    let data = vec![b'a'; CHUNK + 10];
    let file = t.file("notes.txt", &data).await;
    let id = Uuid::from_slice(&file.id).unwrap();
    let key = t.w.media.get(&[id]).await.unwrap()[0]
        .object_key
        .clone()
        .unwrap();
    let stored: Vec<Bytes> = blobs.read(&key).await.unwrap().try_collect().await.unwrap();
    let mut stored = stored.concat();
    assert_eq!(
        stored.len(),
        data.len() + 2 * OVERHEAD,
        "sealed in two chunks"
    );
    // In the second chunk's ciphertext.
    stored[CHUNK + OVERHEAD + 20] ^= 1;
    let mut w = blobs.writer(&key, stored.len() as u64).await.unwrap();
    w.write(Bytes::from(stored)).await.unwrap();
    w.finish().await.unwrap();

    let links =
        t.w.authorize_downloads(
            t.ada,
            &media::AuthorizeDownloads {
                attachment_ids: vec![file.id.clone()],
            },
        )
        .await
        .unwrap();
    let token = links.links[0].path.split("token=").nth(1).unwrap();
    let download = t.w.download(id, token).await.unwrap();
    let mut body = download.body;
    let first = body.try_next().await.unwrap().unwrap();
    assert_eq!(first.len(), CHUNK, "the first chunk is fine");
    assert!(body.try_next().await.is_err(), "the second doesn't open");
    // A token for another file, or none: not found.
    assert_eq!(
        t.w.download(Uuid::now_v7(), token).await.unwrap_err().code,
        MediaErrorCode::NotFound
    );
    assert_eq!(
        t.w.download(id, "nope").await.unwrap_err().code,
        MediaErrorCode::NotFound
    );
    t.world.finish().await;
}

/// With one upload at a time, a second while the first streams is busy;
/// the token isn't used up by that, so it can be tried again.
#[tokio::test]
async fn a_node_takes_only_so_many_uploads_at_once() {
    let Some(t) = Team::new(1).await else {
        return;
    };
    let first = t.begin(t.ada, "slow.txt", 10).await.unwrap();
    let second = t.begin(t.ada, "fast.txt", 2).await.unwrap();
    let w = t.w.clone();
    let id = Uuid::from_slice(&first.attachment_id).unwrap();
    let token = first.upload_token.clone();
    let slow = tokio::spawn(async move {
        w.upload(
            id,
            &token,
            futures_util::stream::pending::<Result<Bytes, Infallible>>(),
        )
        .await
    });
    let files = t.w.files().unwrap().clone();
    while files.uploads.available_permits() > 0 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        t.put(&second, b"hi", 2).await.unwrap_err().code,
        MediaErrorCode::Busy
    );
    slow.abort();
    let _ = slow.await;
    assert_eq!(t.put(&second, b"hi", 2).await.unwrap().filename, "fast.txt");
    t.world.finish().await;
}
