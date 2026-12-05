//! Data keys against a real PostgreSQL (18+) and the in-memory KEK. Each
//! test makes its own database from `KIZUNA_TEST_DATABASE_URL`; without it
//! they pass without running (CI has one). One test talks to a real OpenBao
//! when `KIZUNA_TEST_OPENBAO_URL` is set (see [`a_real_openbao_wraps_and_unwraps`]).
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::sync::Arc;
use std::time::Duration;

use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{
    Error, Kek, KeyCacheConfig, Keys, Owner, Transit, TransitConfig, migrate, pending_migrations,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use uuid::Uuid;
use zeroize::Zeroizing;

const ENV: &str = "KIZUNA_TEST_DATABASE_URL";

struct TestDb {
    admin: PgConnectOptions,
    name: String,
    pool: PgPool,
}

impl TestDb {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var(ENV) else {
            eprintln!("{ENV} not set: skipping");
            return None;
        };
        let admin: PgConnectOptions = url.parse().expect("KIZUNA_TEST_DATABASE_URL");
        let name = format!("kizuna_test_{}", Uuid::now_v7().simple());
        let mut conn = admin.connect().await.expect("connect to the test server");
        conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .await
            .expect("create the test database");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        migrate(&pool).await.expect("migrations");
        Some(Self { admin, name, pool })
    }

    async fn drop(self) {
        self.pool.close().await;
        let mut conn = self.admin.connect().await.expect("connect");
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .expect("drop the test database");
    }

    fn keys(&self, kek: &Arc<FakeKek>) -> Keys {
        Keys::new(
            self.pool.clone(),
            Arc::clone(kek) as Arc<dyn Kek>,
            KeyCacheConfig::default(),
        )
    }

    /// `owner`'s active key, prepared and then settled in a transaction
    /// of its own.
    async fn active(
        &self,
        keys: &Keys,
        owner: Owner,
    ) -> Result<kizuna_module_crypto::DataKey, Error> {
        let prepared = keys.prepare(owner).await?;
        let mut tx = self.pool.begin().await.unwrap();
        let key = keys.settle(&mut tx, prepared).await?;
        tx.commit().await.unwrap();
        Ok(key)
    }

    async fn rows(&self) -> Vec<(i16, Option<Uuid>, Option<Uuid>, bool, String, i32)> {
        sqlx::query_as(
            "SELECT scope, workspace_id, principal_id, active, kek_name, kek_version
             FROM crypto.data_keys ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn migrations_apply_once_and_report_pending() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.expect("safe to run again");
    assert!(pending_migrations(&db.pool).await.unwrap().is_empty());
    db.drop().await;
}

/// The first use makes the key (one wrap), stored wrapped; after that the
/// cache answers without the KEK, and each owner has its own key.
#[tokio::test]
async fn a_key_is_made_once_stored_wrapped_and_then_cached() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let (ws, ada, bo) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let author = Owner::Author {
        workspace: ws,
        principal: ada,
    };
    let first = db.active(&keys, author).await.unwrap();
    assert_eq!(kek.calls(), (1, 0), "made: one wrap");
    let again = db.active(&keys, author).await.unwrap();
    assert_eq!(again.id(), first.id());
    let sealed = first.seal(b"hi", b"aad").unwrap();
    assert_eq!(
        again
            .open(&sealed.ciphertext, &sealed.nonce, b"aad")
            .unwrap(),
        b"hi"
    );
    assert_eq!(kek.calls(), (1, 0), "then cached: no KEK calls");

    let bos = db
        .active(
            &keys,
            Owner::Author {
                workspace: ws,
                principal: bo,
            },
        )
        .await
        .unwrap();
    let shared = db.active(&keys, Owner::Workspace(ws)).await.unwrap();
    assert!(bos.id() != first.id() && shared.id() != first.id() && shared.id() != bos.id());
    assert_eq!(
        db.rows().await,
        vec![
            (1, Some(ws), Some(ada), true, "kizuna-test-kek".into(), 1),
            (1, Some(ws), Some(bo), true, "kizuna-test-kek".into(), 1),
            (3, Some(ws), None, true, "kizuna-test-kek".into(), 1),
        ]
    );
    let wrapped: Vec<u8> =
        sqlx::query_scalar("SELECT wrapped_dek FROM crypto.data_keys WHERE id = $1")
            .bind(first.id())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(
        wrapped.starts_with(b"vault:v1:"),
        "stored as the KEK wrapped it"
    );

    // Another node (a cold cache) unwraps the stored key: the same key.
    let cold = db.keys(&kek);
    let read = db.active(&cold, author).await.unwrap();
    assert_eq!(read.id(), first.id());
    assert_eq!(
        read.open(&sealed.ciphertext, &sealed.nonce, b"aad")
            .unwrap(),
        b"hi"
    );
    db.drop().await;
}

/// A key made in a transaction that rolls back never becomes the owner's
/// key: the next use makes another one.
#[tokio::test]
async fn a_key_from_a_rolled_back_transaction_is_never_used() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let owner = Owner::Workspace(Uuid::now_v7());
    let mut tx = db.pool.begin().await.unwrap();
    let lost = keys
        .settle(&mut tx, keys.prepare(owner).await.unwrap())
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let kept = db.active(&keys, owner).await.unwrap();
    assert_ne!(kept.id(), lost.id());
    assert_eq!(db.rows().await.len(), 1);
    assert_eq!(db.active(&keys, owner).await.unwrap().id(), kept.id());
    db.drop().await;
}

/// The same owner's key asked twice in one transaction that then rolls
/// back: the same key both times, and never used again (the owner's
/// cached active key comes only from a committed row).
#[tokio::test]
async fn a_key_asked_twice_in_a_rolled_back_transaction_is_never_used() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let owner = Owner::Workspace(Uuid::now_v7());
    let mut tx = db.pool.begin().await.unwrap();
    let one = keys
        .settle(&mut tx, keys.prepare(owner).await.unwrap())
        .await
        .unwrap();
    let two = keys
        .settle(&mut tx, keys.prepare(owner).await.unwrap())
        .await
        .unwrap();
    assert_eq!(one.id(), two.id(), "the transaction's own key, read back");
    tx.rollback().await.unwrap();
    let kept = db.active(&keys, owner).await.unwrap();
    assert_ne!(kept.id(), one.id());
    let stored: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM crypto.data_keys")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(stored, [kept.id()]);
    assert_eq!(db.active(&keys, owner).await.unwrap().id(), kept.id());
    db.drop().await;
}

/// A new key is stored only under READ COMMITTED (the race above relies on
/// it); a stronger level is refused plainly, nothing written.
#[tokio::test]
async fn a_new_key_needs_read_committed() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let owner = Owner::Workspace(Uuid::now_v7());
    let prepared = keys.prepare(owner).await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .unwrap();
    let refused = keys.settle(&mut tx, prepared).await;
    assert!(
        matches!(&refused, Err(Error::Database(why)) if why.contains("READ COMMITTED")),
        "{refused:?}"
    );
    tx.rollback().await.unwrap();
    assert!(db.rows().await.is_empty());
    db.drop().await;
}

/// An active key whose wrapped key was erased is a clear error, not "no
/// key" (which would try to make a second active one).
#[tokio::test]
async fn a_destroyed_active_key_is_a_clear_error() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let owner = Owner::Workspace(Uuid::now_v7());
    let made = db.active(&db.keys(&kek), owner).await.unwrap();
    sqlx::query(
        "UPDATE crypto.data_keys SET wrapped_dek = NULL, destroyed_at = now() WHERE id = $1",
    )
    .bind(made.id())
    .execute(&db.pool)
    .await
    .unwrap();
    let cold = db.keys(&kek);
    assert_eq!(
        cold.prepare(owner).await.unwrap_err(),
        Error::Destroyed(made.id())
    );
    db.drop().await;
}

/// The KEK hung: preparing waits on it without holding a connection, so
/// the pool serves everything else meanwhile.
#[tokio::test]
async fn a_hung_kek_holds_no_connection() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    kek.set_stalled(true);
    let waiting: Vec<_> = (0..20)
        .map(|_| {
            let keys = keys.clone();
            tokio::spawn(async move { keys.prepare(Owner::Workspace(Uuid::now_v7())).await })
        })
        .collect();
    for _ in 0..200 {
        if kek.calls().0 == 20 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(kek.calls().0, 20, "all waiting on the KEK");
    let one: i32 = tokio::time::timeout(
        Duration::from_secs(1),
        sqlx::query_scalar("SELECT 1").fetch_one(&db.pool),
    )
    .await
    .expect("a connection is free")
    .unwrap();
    assert_eq!(one, 1);
    kek.set_stalled(false);
    for w in waiting {
        assert!(w.await.unwrap().is_ok());
    }
    db.drop().await;
}

/// Two first uses at once (two nodes): the second waits for the first's
/// commit and uses its key; one active key.
#[tokio::test]
async fn two_first_uses_at_once_end_with_one_key() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let (one, two) = (db.keys(&kek), db.keys(&kek));
    let owner = Owner::Author {
        workspace: Uuid::now_v7(),
        principal: Uuid::now_v7(),
    };
    let mut first = db.pool.begin().await.unwrap();
    let won = one
        .settle(&mut first, one.prepare(owner).await.unwrap())
        .await
        .unwrap();
    let pool = db.pool.clone();
    let second = tokio::spawn(async move {
        let prepared = two.prepare(owner).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        let key = two.settle(&mut tx, prepared).await.unwrap();
        tx.commit().await.unwrap();
        key
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!second.is_finished(), "waits for the first transaction");
    first.commit().await.unwrap();
    let lost = second.await.unwrap();
    assert_eq!(lost.id(), won.id());
    assert_eq!(db.rows().await.len(), 1);
    let sealed = won.seal(b"one key", b"").unwrap();
    assert_eq!(
        lost.open(&sealed.ciphertext, &sealed.nonce, b"").unwrap(),
        b"one key"
    );
    db.drop().await;
}

/// OpenBao down: cached keys keep working; a key that isn't cached (new or
/// stored) can't be had, and nothing is written.
#[tokio::test]
async fn with_the_kek_down_only_cached_keys_work() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let ws = Uuid::now_v7();
    let cached = Owner::Workspace(ws);
    let key = db.active(&keys, cached).await.unwrap();
    let stored = Owner::Author {
        workspace: ws,
        principal: Uuid::now_v7(),
    };
    let elsewhere = db.active(&db.keys(&kek), stored).await.unwrap();

    kek.set_down(true);
    assert_eq!(db.active(&keys, cached).await.unwrap().id(), key.id());
    assert!(
        matches!(db.active(&keys, stored).await, Err(Error::Kek(_))),
        "stored, not cached"
    );
    let new = Owner::Workspace(Uuid::now_v7());
    assert!(matches!(db.active(&keys, new).await, Err(Error::Kek(_))));
    assert_eq!(db.rows().await.len(), 2, "nothing written");
    assert_eq!(keys.load(&[key.id()]).await.unwrap().len(), 1);
    assert!(matches!(
        keys.load(&[elsewhere.id()]).await,
        Err(Error::Kek(_))
    ));

    kek.set_down(false);
    assert_eq!(db.active(&keys, stored).await.unwrap().id(), elsewhere.id());
    db.drop().await;
}

/// Many keys by id: one query and one batch unwrap for the ones not
/// cached; unknown ids are left out.
#[tokio::test]
async fn many_keys_load_with_one_batch_unwrap() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let kek = Arc::new(FakeKek::new());
    let keys = db.keys(&kek);
    let ws = Uuid::now_v7();
    let mut made = Vec::new();
    for _ in 0..3 {
        let owner = Owner::Author {
            workspace: ws,
            principal: Uuid::now_v7(),
        };
        made.push(db.active(&keys, owner).await.unwrap());
    }
    let cold = db.keys(&kek);
    let before = kek.calls().1;
    let mut ids: Vec<Uuid> = made.iter().map(|k| k.id()).collect();
    ids.push(Uuid::now_v7());
    ids.push(ids[0]);
    let loaded = cold.load(&ids).await.unwrap();
    assert_eq!(loaded.len(), 3);
    assert_eq!(kek.calls().1 - before, 1, "one batch");
    for k in &made {
        let sealed = k.seal(b"x", b"y").unwrap();
        assert_eq!(
            loaded[&k.id()]
                .open(&sealed.ciphertext, &sealed.nonce, b"y")
                .unwrap(),
            b"x"
        );
    }
    cold.load(&ids).await.unwrap();
    assert_eq!(kek.calls().1 - before, 1, "then cached");
    assert!(cold.load(&[]).await.unwrap().is_empty());
    db.drop().await;
}

/// Against a real OpenBao: wrap, then unwrap in a batch.
/// `KIZUNA_TEST_OPENBAO_URL`, `KIZUNA_TEST_OPENBAO_KEY` (a Transit key),
/// `KIZUNA_TEST_OPENBAO_ROLE_ID` and `KIZUNA_TEST_OPENBAO_SECRET_ID` (an
/// AppRole allowed `transit/encrypt` and `transit/decrypt` on it); skipped
/// without them.
#[tokio::test]
async fn a_real_openbao_wraps_and_unwraps() {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let (Some(url), Some(key), Some(role_id), Some(secret_id)) = (
        var("KIZUNA_TEST_OPENBAO_URL"),
        var("KIZUNA_TEST_OPENBAO_KEY"),
        var("KIZUNA_TEST_OPENBAO_ROLE_ID"),
        var("KIZUNA_TEST_OPENBAO_SECRET_ID"),
    ) else {
        eprintln!("KIZUNA_TEST_OPENBAO_* not set: skipping");
        return;
    };
    let transit = Transit::new(TransitConfig {
        url,
        key,
        role_id: Zeroizing::new(role_id),
        secret_id: Zeroizing::new(secret_id),
    })
    .unwrap();
    let a = transit.wrap(&[7u8; 32]).await.unwrap();
    let b = transit.wrap(&[9u8; 32]).await.unwrap();
    assert!(a.version >= 1);
    let plain = transit.unwrap(&[a.ciphertext, b.ciphertext]).await.unwrap();
    assert_eq!(plain[0].as_deref().map(Vec::as_slice), Some(&[7u8; 32][..]));
    assert_eq!(plain[1].as_deref().map(Vec::as_slice), Some(&[9u8; 32][..]));
}
