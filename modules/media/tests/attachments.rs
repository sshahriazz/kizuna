//! The attachments table against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it). Each test makes its
//! own database and drops it.
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use kizuna_module_media::{Attachments, New, State, Stored};
use uuid::Uuid;

mod common;
use common::TestDb;

fn new(channel: Uuid, uploader: Uuid) -> New {
    New {
        id: Uuid::now_v7(),
        workspace: Some(Uuid::now_v7()),
        channel: Some(channel),
        uploader,
        key_id: Uuid::now_v7(),
        filename_ct: b"sealed name".to_vec(),
        filename_nonce: vec![7; 12],
        size: 1234,
        upload_token_sha256: vec![9; 32],
        upload_secs: 900,
        preview_of: None,
        picture: None,
    }
}

fn stored(key: &str, state: State) -> Stored {
    Stored {
        object_key: key.into(),
        content_type: "image/png".into(),
        sha256: vec![1; 32],
        width: Some(3),
        height: Some(2),
        state,
    }
}

async fn begin(db: &TestDb, f: &New) {
    let mut conn = db.pool.acquire().await.unwrap();
    Attachments::begin(&mut conn, f).await.unwrap();
}

async fn attach(db: &TestDb, ids: &[Uuid], uploader: Uuid, channel: Uuid) -> usize {
    let mut tx = db.pool.begin().await.unwrap();
    let n = Attachments::attach_in(&mut tx, ids, uploader, channel, Uuid::now_v7())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    n
}

/// Begun → stored once → attached only by its uploader, in its channel,
/// when ready and unsent; failed and quarantined files never attach.
#[tokio::test]
async fn files_move_one_way_and_attach_only_when_ready_and_theirs() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let a = Attachments::new(db.pool.clone());
    let (ada, bo, general) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (png, bad, broken) = (new(general, ada), new(general, ada), new(general, ada));
    for f in [&png, &bad, &broken] {
        begin(&db, f).await;
    }
    let got = a.get(&[png.id]).await.unwrap().remove(0);
    assert_eq!(
        (got.state, got.object_key, got.size_bytes),
        (State::Uploading, None, 1234)
    );
    // The upload is taken once, with its token.
    assert_eq!(a.claim_upload(png.id, &[8; 32]).await.unwrap(), None);
    assert_eq!(
        a.claim_upload(png.id, &[9; 32]).await.unwrap().unwrap().id,
        png.id
    );
    assert_eq!(
        a.claim_upload(png.id, &[9; 32]).await.unwrap(),
        None,
        "once"
    );
    assert_eq!(got.filename_ct, b"sealed name");
    // Not ready yet: nothing attaches.
    assert_eq!(attach(&db, &[png.id], ada, general).await, 0);

    assert!(
        a.stored(png.id, &stored("files/a", State::Ready))
            .await
            .unwrap()
    );
    assert!(
        !a.stored(png.id, &stored("files/b", State::Ready))
            .await
            .unwrap(),
        "once"
    );
    assert!(
        a.stored(bad.id, &stored("files/c", State::Quarantined))
            .await
            .unwrap()
    );
    assert!(a.failed(broken.id).await.unwrap());
    assert!(!a.failed(png.id).await.unwrap(), "stored already");
    let got = a.get(&[png.id]).await.unwrap().remove(0);
    assert_eq!(
        (got.state, got.object_key.as_deref(), got.width, got.height),
        (State::Ready, Some("files/a"), Some(3), Some(2))
    );

    // Someone else's, another channel, quarantined or failed: none.
    assert_eq!(attach(&db, &[png.id], bo, general).await, 0);
    assert_eq!(attach(&db, &[png.id], ada, Uuid::now_v7()).await, 0);
    assert_eq!(attach(&db, &[bad.id, broken.id], ada, general).await, 0);
    // Rolled back: still free.
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        Attachments::attach_in(&mut tx, &[png.id], ada, general, Uuid::now_v7())
            .await
            .unwrap(),
        1
    );
    tx.rollback().await.unwrap();
    assert_eq!(attach(&db, &[png.id, bad.id], ada, general).await, 1);
    assert!(a.get(&[png.id]).await.unwrap()[0].message_id.is_some());
    assert_eq!(attach(&db, &[png.id], ada, general).await, 0, "sent once");
    assert_eq!(attach(&db, &[], ada, general).await, 0);
    db.drop().await;
}

/// Cancelling is the uploader's, for an unsent file; the sweep takes the
/// unsent (marking them before their bytes go), never a sent one, and
/// tries a deleted file's bytes again until they're forgotten. A sent
/// file discarded with its message (7.1) is swept at once.
#[tokio::test]
async fn cancel_and_the_sweep_take_only_unsent_files() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let a = Attachments::new(db.pool.clone());
    let (ada, bo, general) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (sent, kept, left, begun) = (
        new(general, ada),
        new(general, ada),
        new(general, ada),
        new(general, ada),
    );
    for (f, key) in [(&sent, "files/s"), (&kept, "files/k"), (&left, "files/l")] {
        begin(&db, f).await;
        a.stored(f.id, &stored(key, State::Ready)).await.unwrap();
    }
    begin(&db, &begun).await;
    assert_eq!(attach(&db, &[sent.id], ada, general).await, 1);

    assert_eq!(a.cancel(kept.id, bo).await.unwrap(), None, "not Bo's");
    assert_eq!(a.cancel(sent.id, ada).await.unwrap(), None, "sent");
    let gone = a.cancel(kept.id, ada).await.unwrap().unwrap();
    assert_eq!(gone.object_key.as_deref(), Some("files/k"));
    assert_eq!(a.cancel(kept.id, ada).await.unwrap(), None, "once");
    assert_eq!(attach(&db, &[kept.id], ada, general).await, 0);

    // Nothing is a day old yet; the cancelled file's bytes are still to
    // go, at any age.
    let early: Vec<Uuid> = a
        .sweep(86_400, 100)
        .await
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(early, [kept.id]);
    // As if it were: the unsent, and the cancelled one whose bytes remain.
    let mut swept = a.sweep(-1, 100).await.unwrap();
    swept.sort_by_key(|s| s.id);
    let mut want = vec![kept.id, left.id, begun.id];
    want.sort();
    assert_eq!(swept.iter().map(|s| s.id).collect::<Vec<_>>(), want);
    for f in [&left, &begun] {
        assert_eq!(a.get(&[f.id]).await.unwrap()[0].state, State::Deleted);
    }
    assert_eq!(attach(&db, &[left.id], ada, general).await, 0, "swept");
    // Bytes not yet forgotten: offered again (the never-stored one has
    // none); once forgotten, never.
    let mut again = a.sweep(-1, 100).await.unwrap();
    again.sort_by_key(|s| s.id);
    let mut stored_ones = vec![kept.id, left.id];
    stored_ones.sort();
    assert_eq!(again.iter().map(|s| s.id).collect::<Vec<_>>(), stored_ones);
    a.forget(&want).await.unwrap();
    let again = a.sweep(-1, 100).await.unwrap();
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(a.get(&[sent.id]).await.unwrap()[0].state, State::Ready);

    // Its message deleted: discarded in that transaction, then swept.
    let mut tx = db.pool.begin().await.unwrap();
    let dropped = Attachments::discard_in(&mut tx, &[sent.id, kept.id])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(dropped.len(), 1, "the cancelled one was deleted already");
    assert_eq!(dropped[0].object_key.as_deref(), Some("files/s"));
    let swept: Vec<Uuid> = a
        .sweep(86_400, 100)
        .await
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(swept, [sent.id]);
    db.drop().await;
}

/// An upload token expires; a grant covers its files until it does, and
/// expired grants are swept.
#[tokio::test]
async fn tokens_expire_and_grants_cover_only_their_files() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let a = Attachments::new(db.pool.clone());
    let (ada, general) = (Uuid::now_v7(), Uuid::now_v7());
    let late = New {
        upload_secs: -1,
        ..new(general, ada)
    };
    begin(&db, &late).await;
    assert_eq!(
        a.claim_upload(late.id, &[9; 32]).await.unwrap(),
        None,
        "expired"
    );

    let (mine, other) = (Uuid::now_v7(), Uuid::now_v7());
    a.grant(&[1; 32], ada, &[mine], 600).await.unwrap();
    a.grant(&[2; 32], ada, &[mine], -1).await.unwrap();
    assert!(a.granted(&[1; 32], mine).await.unwrap());
    assert!(!a.granted(&[1; 32], other).await.unwrap());
    assert!(!a.granted(&[3; 32], mine).await.unwrap());
    assert!(!a.granted(&[2; 32], mine).await.unwrap(), "expired");
    assert_eq!(a.sweep_grants(100).await.unwrap(), 1);
    assert!(a.granted(&[1; 32], mine).await.unwrap());
    db.drop().await;
}
