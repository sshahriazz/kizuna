//! Custom status (slice 8.4) against a real PostgreSQL: kept and read with
//! the profile, its text sealed by the caller; cleared by an empty one or
//! by its time passing.

mod common;

use common::TestDb;
use kizuna_module_identity::Store;
use kizuna_module_identity::store::status::{SealedStatus, SealedText, StatusPut};
use uuid::Uuid;

#[tokio::test]
async fn a_status_is_kept_until_it_clears() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let (ada, bo) = (db.person(&id, "ada").await, db.person(&id, "bo").await);
    let text = SealedText {
        key_id: Uuid::now_v7(),
        ciphertext: b"sealed".to_vec(),
        nonce: vec![7; 12],
    };
    // 2100-01-01: far enough ahead, and whole milliseconds round-trip.
    let at = 4_102_444_800_123;
    let mut tx = db.pool.begin().await.unwrap();
    let kept = Store::set_status_in(
        &mut tx,
        ada,
        &StatusPut {
            emoji: Some("🌴"),
            text: Some(&text),
            expires_at_ms: Some(at),
        },
    )
    .await
    .unwrap()
    .unwrap();
    tx.commit().await.unwrap();
    let holiday = SealedStatus {
        emoji: "🌴".into(),
        text: Some(text),
        expires_at_ms: at,
    };
    assert_eq!(kept.status.as_ref(), Some(&holiday));
    // The profile itself is left for the caller to fill in.
    assert_eq!(kept.profile.status, None);
    let rows = store.profile_rows(&[ada, bo]).await.unwrap();
    let of = |who: Uuid| {
        rows.iter()
            .find(|r| r.profile.principal_id == who.as_bytes())
            .and_then(|r| r.status.clone())
    };
    assert_eq!((of(ada), of(bo)), (Some(holiday), None));

    // Its time passes: left out, though still kept.
    sqlx::query(
        "UPDATE identity.profiles SET status_expires_at = now() - interval '1 second'
         WHERE principal_id = $1",
    )
    .bind(ada)
    .execute(&db.pool)
    .await
    .unwrap();
    let rows = store.profile_rows(&[ada]).await.unwrap();
    assert_eq!(rows[0].status, None);

    // An empty one clears it, its time with it; nobody isn't changed.
    let mut conn = db.pool.acquire().await.unwrap();
    let cleared = Store::set_status_in(
        &mut conn,
        ada,
        &StatusPut {
            emoji: Some(""),
            expires_at_ms: Some(at),
            ..StatusPut::default()
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cleared.status, None);
    let left: (Option<i64>,) = sqlx::query_as(
        "SELECT (extract(epoch FROM status_expires_at) * 1000)::int8
         FROM identity.profiles WHERE principal_id = $1",
    )
    .bind(ada)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(left.0, None);
    let none = StatusPut::default();
    let nobody = Store::set_status_in(&mut conn, Uuid::now_v7(), &none);
    assert_eq!(nobody.await.unwrap(), None);
    // A text without its key is refused by the table.
    let half =
        sqlx::query("UPDATE identity.profiles SET status_text_ct = 'x' WHERE principal_id = $1")
            .bind(ada)
            .execute(&db.pool)
            .await;
    assert!(half.is_err());
    drop(conn);
    db.drop().await;
}
