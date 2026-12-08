//! No key for a person after their erasure (follow-up to slice 14.2):
//! the race between storing a new key and the erasure's commit, played
//! out step by step against a real PostgreSQL (`KIZUNA_TEST_DATABASE_URL`;
//! skipped without it).
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::sync::Arc;
use std::time::Duration;

use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Error, Keys, Owner};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::TestDb;

/// Waits until some session waits for an advisory lock (the erasure,
/// queued behind a key being stored).
async fn until_an_advisory_lock_waits(pool: &PgPool) {
    for _ in 0..500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND NOT granted",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("nothing waited for the person's erasure lock");
}

async fn erase(pool: &PgPool, principal: Uuid) -> Vec<Uuid> {
    let mut tx = pool.begin().await.unwrap();
    let destroyed = Keys::destroy_person_in(&mut tx, principal).await.unwrap();
    tx.commit().await.unwrap();
    destroyed
}

async fn wrapped(pool: &PgPool, id: Uuid) -> Option<Vec<u8>> {
    sqlx::query_scalar("SELECT wrapped_dek FROM crypto.data_keys WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A key being stored when the erasure starts: the erasure waits for its
/// transaction, then destroys it with the rest.
#[tokio::test]
async fn a_key_stored_as_the_erasure_starts_is_destroyed_with_the_rest() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let ada = Uuid::now_v7();
    let old = db.active(&keys, Owner::Personal(ada)).await.unwrap();
    let owner = Owner::Author {
        workspace: Uuid::now_v7(),
        principal: ada,
    };
    let prepared = keys.prepare(owner).await.unwrap();
    let mut storing = db.pool.begin().await.unwrap();
    let new = keys.settle(&mut storing, prepared).await.unwrap();

    let pool = db.pool.clone();
    let erasure = tokio::spawn(async move { erase(&pool, ada).await });
    until_an_advisory_lock_waits(&db.pool).await;
    assert!(!erasure.is_finished(), "the erasure waits for the key");
    storing.commit().await.unwrap();

    let mut destroyed = erasure.await.unwrap();
    destroyed.sort();
    let mut both = vec![old.id(), new.id()];
    both.sort();
    assert_eq!(destroyed, both, "the key stored meanwhile went too");
    assert_eq!(wrapped(&db.pool, new.id()).await, None);
    assert_eq!(
        db.keys(&kek).prepare(owner).await.unwrap_err(),
        Error::Erased(ada)
    );
    db.drop().await;
}

/// A key prepared before the erasure and stored after it is refused, and
/// so is every later one; other people's and the workspace's keys go on.
#[tokio::test]
async fn a_key_prepared_before_the_erasure_is_refused_after_it() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let (ws, ada, bo) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let owner = Owner::Author {
        workspace: ws,
        principal: ada,
    };
    let early = keys.prepare(owner).await.unwrap();
    let personal = keys.prepare(Owner::Personal(ada)).await.unwrap();
    assert!(erase(&db.pool, ada).await.is_empty(), "no key yet");

    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        keys.settle(&mut tx, early).await.unwrap_err(),
        Error::Erased(ada)
    );
    tx.rollback().await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        keys.settle(&mut tx, personal).await.unwrap_err(),
        Error::Erased(ada)
    );
    tx.rollback().await.unwrap();
    assert_eq!(keys.prepare(owner).await.unwrap_err(), Error::Erased(ada));
    assert!(db.rows().await.is_empty(), "no key of theirs was stored");

    db.active(
        &keys,
        Owner::Author {
            workspace: ws,
            principal: bo,
        },
    )
    .await
    .unwrap();
    db.active(&keys, Owner::Workspace(ws)).await.unwrap();
    assert_eq!(db.rows().await.len(), 2);
    assert!(
        erase(&db.pool, ada).await.is_empty(),
        "a repeat is harmless"
    );
    db.drop().await;
}
