//! An export with uploads damaged in storage (slice 14.1 follow-up):
//! they're left out and listed, and the rest of the package is made.

use std::collections::HashMap;

use bytes::Bytes;
use futures_util::TryStreamExt as _;
use kizuna_contract_compliance::DataRequestStatus;
use kizuna_module_media::Blobs;
use kizuna_module_media::pieces::{CHUNK, OVERHEAD};
use serde_json::Value;
use uuid::Uuid;

use super::super::files::tests::Team;
use crate::zip::tests::read;

/// Flips a byte in the second chunk of `file`'s stored bytes.
async fn damage(t: &Team, blobs: &Blobs, file: &[u8]) -> Uuid {
    let id = Uuid::from_slice(file).unwrap();
    let key = t.w.media.get(&[id]).await.unwrap()[0]
        .object_key
        .clone()
        .unwrap();
    let stored: Vec<Bytes> = blobs.read(&key).await.unwrap().try_collect().await.unwrap();
    let mut stored = stored.concat();
    stored[CHUNK + OVERHEAD + 20] ^= 1;
    let mut w = blobs.writer(&key, stored.len() as u64).await.unwrap();
    w.write(Bytes::from(stored)).await.unwrap();
    w.finish().await.unwrap();
    id
}

/// A small and a large upload damaged, one intact: the export is made,
/// with the intact one and the other two listed as unreadable.
#[tokio::test]
async fn a_damaged_upload_is_left_out_not_fatal() {
    let blobs = Blobs::in_memory();
    let Some(t) = Team::with_blobs(2, blobs.clone()).await else {
        return;
    };
    let fine = t.file("fine.txt", b"all good").await;
    let small = t.file("small.txt", &vec![b's'; CHUNK + 10]).await;
    let big_data = vec![b'b'; 8 * 1024 * 1024 + CHUNK];
    let begun = t
        .begin(t.ada, "big.bin", big_data.len() as u64)
        .await
        .unwrap();
    let big = t.put(&begun, &big_data, 1_000_000).await.unwrap();
    let small = damage(&t, &blobs, &small.id).await;
    let big = damage(&t, &blobs, &big.id).await;

    let asked = t.w.request_data_export(t.ada).await.unwrap();
    let id = Uuid::from_slice(&asked.id).unwrap();
    let (_, ready) = t.w.make_export(id, false).await.unwrap().unwrap();
    assert_eq!(ready.status(), DataRequestStatus::Ready);
    let got = t.w.download_export(id, t.ada).await.unwrap();
    let parts: Vec<Bytes> = got.body.try_collect().await.unwrap();
    let entries: HashMap<String, Vec<u8>> = read(&parts.concat()).into_iter().collect();

    let fine = Uuid::from_slice(&fine.id).unwrap();
    assert_eq!(entries[&format!("files/{fine}-fine.txt")], b"all good");
    assert!(
        !entries
            .keys()
            .any(|k| k.contains("small.txt") || k.contains("big.bin"))
    );
    let files: Value = serde_json::from_slice(&entries["files.json"]).unwrap();
    for (bad, name) in [(small, "small.txt"), (big, "big.bin")] {
        let listed = &files["names"][bad.to_string()];
        assert_eq!(listed["name"], name);
        assert_eq!(listed["unreadable"], true);
    }
    let manifest: Value = serde_json::from_slice(&entries["manifest.json"]).unwrap();
    let mut left_out: Vec<&str> = manifest["unreadable_files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    left_out.sort_unstable();
    let (small, big) = (small.to_string(), big.to_string());
    let mut expected = vec![small.as_str(), big.as_str()];
    expected.sort_unstable();
    assert_eq!(left_out, expected);
    t.world.finish().await;
}
