//! Pictures (slice 11.5) against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it). Each test makes its
//! own database and drops it.
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use kizuna_module_media::{Attachments, New, Picture, State, Stored};
use uuid::Uuid;

mod common;
use common::TestDb;

fn picture(kind: Picture, workspace: Option<Uuid>, uploader: Uuid) -> New {
    New {
        id: Uuid::now_v7(),
        workspace,
        channel: None,
        uploader,
        key_id: Uuid::now_v7(),
        filename_ct: b"sealed name".to_vec(),
        filename_nonce: vec![7; 12],
        size: 1234,
        upload_token_sha256: vec![9; 32],
        upload_secs: 900,
        preview_of: None,
        picture: Some(kind),
    }
}

async fn stored(a: &Attachments, f: &New) {
    let done = a
        .stored(
            f.id,
            &Stored {
                object_key: format!("files/{}", f.id),
                content_type: "image/png".into(),
                sha256: vec![1; 32],
                width: Some(256),
                height: Some(256),
                state: State::Ready,
            },
        )
        .await
        .unwrap();
    assert!(done);
}

async fn use_it(db: &TestDb, f: &New, who: Uuid, kind: Picture, ws: Option<Uuid>) -> bool {
    let mut tx = db.pool.begin().await.unwrap();
    let used = Attachments::use_picture_in(&mut tx, f.id, who, kind, ws)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    used
}

/// A picture has no channel; only its uploader's own ready one of the
/// right kind (and workspace) is used, and a used one is never swept nor
/// cancelled; released, it is deleted and swept. No channel, no picture:
/// the table refuses both.
#[tokio::test]
async fn pictures_are_kept_while_used() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let a = Attachments::new(db.pool.clone());
    let (ada, bo, studio) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let avatar = picture(Picture::Avatar, None, ada);
    let icon = picture(Picture::Icon, Some(studio), ada);
    let spare = picture(Picture::Avatar, None, ada);
    let mut conn = db.pool.acquire().await.unwrap();
    for f in [&avatar, &icon, &spare] {
        Attachments::begin(&mut conn, f).await.unwrap();
    }
    // An icon needs its workspace; a file needs a channel.
    let mut stray = picture(Picture::Icon, None, ada);
    assert!(Attachments::begin(&mut conn, &stray).await.is_err());
    stray.picture = None;
    assert!(Attachments::begin(&mut conn, &stray).await.is_err());
    drop(conn);

    assert!(
        !use_it(&db, &avatar, ada, Picture::Avatar, None).await,
        "not ready"
    );
    for f in [&avatar, &icon, &spare] {
        stored(&a, f).await;
    }
    assert!(
        !use_it(&db, &avatar, bo, Picture::Avatar, None).await,
        "not Bo's"
    );
    assert!(
        !use_it(&db, &avatar, ada, Picture::Icon, None).await,
        "not an icon"
    );
    assert!(
        !use_it(&db, &icon, ada, Picture::Icon, Some(bo)).await,
        "not that workspace"
    );
    assert!(use_it(&db, &avatar, ada, Picture::Avatar, None).await);
    assert!(use_it(&db, &icon, ada, Picture::Icon, Some(studio)).await);
    let got = a.get(&[avatar.id]).await.unwrap().remove(0);
    assert_eq!(
        (got.channel_id, got.picture, got.used),
        (None, Some(Picture::Avatar), true)
    );

    // Used: never cancelled, never swept; the spare is.
    assert_eq!(a.cancel(avatar.id, ada).await.unwrap(), None);
    let swept: Vec<Uuid> = a
        .sweep(-1, 100)
        .await
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(swept, [spare.id]);

    // Replaced: released, then swept.
    let mut tx = db.pool.begin().await.unwrap();
    let gone = Attachments::release_in(&mut tx, avatar.id)
        .await
        .unwrap()
        .unwrap();
    assert!(
        Attachments::release_in(&mut tx, avatar.id)
            .await
            .unwrap()
            .is_none()
    );
    tx.commit().await.unwrap();
    assert_eq!(gone.object_key.unwrap(), format!("files/{}", avatar.id));
    assert_eq!(a.get(&[avatar.id]).await.unwrap()[0].state, State::Deleted);
    let swept: Vec<Uuid> = a
        .sweep(-1, 100)
        .await
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert!(swept.contains(&avatar.id) && !swept.contains(&icon.id));
    db.drop().await;
}
