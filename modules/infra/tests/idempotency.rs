//! Command idempotency against a real PostgreSQL (18+). Each test makes
//! its own database from `KIZUNA_TEST_DATABASE_URL`; without it they pass
//! without running (CI has one).
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::time::Duration;

use kizuna_module_infra::{
    Claim, Error, Idempotency, Outcome, Request, claim, migrate, pending_migrations, record,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use uuid::Uuid;

const ENV: &str = "KIZUNA_TEST_DATABASE_URL";
const SEND: &str = "messaging.send_message";
const CREATE: &str = "conversation.create_channel";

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
            .max_connections(10)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
        assert_eq!(pending_migrations(&pool).await.unwrap(), [1, 2, 3, 4]);
        migrate(&pool).await.unwrap();
        migrate(&pool).await.unwrap();
        assert!(pending_migrations(&pool).await.unwrap().is_empty());
        Some(Self { admin, name, pool })
    }

    async fn drop(self) {
        self.pool.close().await;
        let mut conn = self.admin.connect().await.unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .unwrap();
    }

    async fn rows(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM infra.idempotency")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// The same request each time (its hash).
const SAME: [u8; 32] = [7; 32];

fn asked(principal: Uuid, key: Uuid, command: &str) -> Request<'_> {
    Request {
        principal,
        key,
        command,
        hash: &SAME,
    }
}

/// A new key goes ahead; once committed, the same key gets the stored
/// result, from the transaction and from the fast path; another person's
/// same key is theirs; a key reused for another command is refused.
#[tokio::test]
async fn a_key_runs_once_and_answers_the_same_after() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (ada, bo, key) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let create = asked(ada, key, CREATE);
    let idem = Idempotency::new(db.pool.clone());
    assert_eq!(idem.find(&create).await.unwrap(), None);

    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(claim(&mut tx, &create, None).await.unwrap(), Claim::New);
    record(&mut tx, &create, b"the channel").await.unwrap();
    tx.commit().await.unwrap();

    let done = Claim::Done(Outcome::Reply(b"the channel".to_vec()));
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(claim(&mut tx, &create, None).await.unwrap(), done);
    drop(tx);
    assert_eq!(
        idem.find(&create).await.unwrap(),
        Some(Outcome::Reply(b"the channel".to_vec()))
    );
    // Another person with the same key: their own.
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        claim(&mut tx, &asked(bo, key, CREATE), None).await.unwrap(),
        Claim::New
    );
    drop(tx);
    // The same key for another command.
    let other = asked(ada, key, SEND);
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        claim(&mut tx, &other, Some((Uuid::now_v7(), Uuid::now_v7()))).await,
        Err(Error::OtherCommand {
            first: CREATE.into()
        })
    );
    drop(tx);
    assert!(matches!(
        idem.find(&other).await,
        Err(Error::OtherCommand { .. })
    ));
    // The same key and command with another request.
    let edited = Request {
        hash: &[8; 32],
        ..create
    };
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        claim(&mut tx, &edited, None).await,
        Err(Error::OtherRequest)
    );
    drop(tx);
    assert_eq!(idem.find(&edited).await, Err(Error::OtherRequest));
    assert_eq!(db.rows().await, 1);
    db.drop().await;
}

/// A send stores the message it wrote; recording a reply over it is an
/// error, as is recording for a key never claimed.
#[tokio::test]
async fn a_send_stores_its_message() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (ada, key) = (Uuid::now_v7(), Uuid::now_v7());
    let send = asked(ada, key, SEND);
    let (channel, message) = (Uuid::now_v7(), Uuid::now_v7());
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        claim(&mut tx, &send, Some((channel, message)))
            .await
            .unwrap(),
        Claim::New
    );
    assert!(record(&mut tx, &send, b"x").await.is_err());
    drop(tx);
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        claim(&mut tx, &send, Some((channel, message)))
            .await
            .unwrap(),
        Claim::New,
        "rolled back: the key is free again"
    );
    tx.commit().await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        claim(&mut tx, &send, Some((Uuid::now_v7(), Uuid::now_v7())))
            .await
            .unwrap(),
        Claim::Done(Outcome::Message { channel, message }),
        "the first message, not this one"
    );
    drop(tx);
    let mut tx = db.pool.begin().await.unwrap();
    assert!(
        record(&mut tx, &asked(ada, Uuid::now_v7(), CREATE), b"x")
            .await
            .is_err()
    );
    drop(tx);
    db.drop().await;
}

/// O7: the keys a person's sends went with, found by the messages they
/// wrote; never for another person, nor a command that wrote none.
#[tokio::test]
async fn sends_are_found_by_the_messages_they_wrote() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let (key, message, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let mut tx = db.pool.begin().await.unwrap();
    let wrote = Some((Uuid::now_v7(), message));
    claim(&mut tx, &asked(ada, key, SEND), wrote).await.unwrap();
    claim(&mut tx, &asked(ada, other, CREATE), None)
        .await
        .unwrap();
    record(&mut tx, &asked(ada, other, CREATE), b"x")
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let idem = Idempotency::new(db.pool.clone());
    assert_eq!(
        idem.sent_with(ada, &[Uuid::now_v7(), message, other])
            .await
            .unwrap(),
        [(message, key)]
    );
    assert!(
        idem.sent_with(bo, &[message]).await.unwrap().is_empty(),
        "never another person's"
    );
    assert!(idem.sent_with(ada, &[]).await.unwrap().is_empty());
    db.drop().await;
}

/// Two commands with one key at once: the second waits for the first and
/// gets its result (committed), or runs (rolled back).
#[tokio::test]
async fn concurrent_claims_wait_for_the_first() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let (ada, key) = (Uuid::now_v7(), Uuid::now_v7());
    for commits in [true, false] {
        let key = if commits { key } else { Uuid::now_v7() };
        let mut first = db.pool.begin().await.unwrap();
        assert_eq!(
            claim(&mut first, &asked(ada, key, CREATE), None)
                .await
                .unwrap(),
            Claim::New
        );
        record(&mut first, &asked(ada, key, CREATE), b"first")
            .await
            .unwrap();
        let pool = db.pool.clone();
        let second = tokio::spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let got = claim(&mut tx, &asked(ada, key, CREATE), None)
                .await
                .unwrap();
            if got == Claim::New {
                record(&mut tx, &asked(ada, key, CREATE), b"second")
                    .await
                    .unwrap();
                tx.commit().await.unwrap();
            }
            got
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!second.is_finished(), "waits on the first's row");
        if commits {
            first.commit().await.unwrap();
            assert_eq!(
                second.await.unwrap(),
                Claim::Done(Outcome::Reply(b"first".to_vec()))
            );
        } else {
            first.rollback().await.unwrap();
            assert_eq!(second.await.unwrap(), Claim::New);
        }
    }
    db.drop().await;
}

/// Keys older than a day go, in batches, oldest first; newer ones stay.
#[tokio::test]
async fn keys_are_pruned_after_a_day() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let ada = Uuid::now_v7();
    for age_hours in [0, 23, 25, 26, 30, 48] {
        sqlx::query(
            "INSERT INTO infra.idempotency
               (principal_id, key, command, request_hash, result, created_at)
             VALUES ($1, $2, 'x', $4, '', now() - make_interval(hours => $3))",
        )
        .bind(ada)
        .bind(Uuid::now_v7())
        .bind(age_hours)
        .bind(SAME.as_slice())
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let idem = Idempotency::new(db.pool.clone());
    assert_eq!(idem.prune(3).await.unwrap(), 3);
    assert_eq!(idem.prune(3).await.unwrap(), 1);
    assert_eq!(idem.prune(3).await.unwrap(), 0);
    let left: Vec<f64> = sqlx::query_scalar(
        "SELECT round(extract(epoch FROM now() - created_at) / 3600)::float8
         FROM infra.idempotency ORDER BY created_at DESC",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(left, [0.0, 23.0]);
    db.drop().await;
}
