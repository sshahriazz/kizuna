//! "Export my data" requests (slice 14.1) against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it).

use kizuna_module_compliance::{Artifact, Compliance, Kind, Status};
use uuid::Uuid;

mod common;
use common::TestDb;

fn artifact() -> Artifact {
    Artifact {
        object_key: "exports/abc".into(),
        key_id: Uuid::now_v7(),
        size: 1234,
    }
}

/// One at a time: asking again finds the one in flight; once it is done,
/// a new one can be asked for.
#[tokio::test]
async fn one_export_at_a_time_through_its_life() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let c = Compliance::new(db.pool.clone());
    let ada = Uuid::now_v7();
    let bo = Uuid::now_v7();

    let (first, new) = c.request_export(ada, 30).await.unwrap();
    assert!(new);
    assert_eq!((first.kind, first.status), (Kind::Export, Status::Received));
    assert!(first.due_at_ms > first.requested_at_ms);
    let (again, new) = c.request_export(ada, 30).await.unwrap();
    assert!(!new);
    assert_eq!(again.id, first.id);
    // Someone else's is their own.
    let (other, new) = c.request_export(bo, 30).await.unwrap();
    assert!(new);
    assert_ne!(other.id, first.id);

    // Running: still the one in flight; a repeated start is fine.
    assert_eq!(c.start_export(first.id).await.unwrap(), Some(ada));
    assert_eq!(c.start_export(first.id).await.unwrap(), Some(ada));
    assert_eq!(c.request_export(ada, 30).await.unwrap().0.id, first.id);
    // Not downloadable before it is ready.
    assert_eq!(c.download(first.id, ada).await.unwrap(), None);

    let a = artifact();
    let ready = c.export_ready(first.id, &a, 7).await.unwrap().unwrap();
    assert_eq!(ready.status, Status::Completed);
    assert_eq!(ready.size, Some(1234));
    let expires = ready.expires_at_ms.unwrap();
    let done = ready.completed_at_ms.unwrap();
    assert!((expires - done - 7 * 86_400_000).abs() < 1_000);
    // Ready twice changes nothing; nor does a late failure or start.
    assert_eq!(c.export_ready(first.id, &a, 7).await.unwrap(), None);
    assert_eq!(c.export_failed(first.id).await.unwrap(), None);
    assert_eq!(c.start_export(first.id).await.unwrap(), None);

    // Only its owner downloads it.
    assert_eq!(c.download(first.id, ada).await.unwrap(), Some(a.clone()));
    assert_eq!(c.download(first.id, bo).await.unwrap(), None);
    assert_eq!(c.download(Uuid::now_v7(), ada).await.unwrap(), None);

    // A new one may be asked for now; the newest comes first.
    let (second, new) = c.request_export(ada, 30).await.unwrap();
    assert!(new);
    let listed = c.requests(ada, 20).await.unwrap();
    assert_eq!(
        listed.iter().map(|r| r.id).collect::<Vec<_>>(),
        [second.id, first.id]
    );
    let failed = c.export_failed(second.id).await.unwrap().unwrap();
    assert_eq!(failed.status, Status::Failed);
    assert_eq!(c.start_export(second.id).await.unwrap(), None);

    // Nothing has expired yet.
    assert!(c.expired_exports(10).await.unwrap().is_empty());
    // Its time passes: it is swept, then gone.
    sqlx::query(
        "UPDATE compliance.dsr_requests SET expires_at = now() - interval '1 second' WHERE id = $1",
    )
    .bind(first.id)
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(c.download(first.id, ada).await.unwrap(), None);
    assert_eq!(
        c.expired_exports(10).await.unwrap(),
        vec![(first.id, a.clone())]
    );
    let gone = c.forget_artifact(first.id).await.unwrap().unwrap();
    assert_eq!(gone.status, Status::Expired);
    assert_eq!(c.forget_artifact(first.id).await.unwrap(), None);
    assert!(c.expired_exports(10).await.unwrap().is_empty());
    assert_eq!(
        c.request(first.id).await.unwrap().unwrap().status,
        Status::Expired
    );

    db.drop().await;
}

/// Two asking at once make one.
#[tokio::test]
async fn asking_twice_at_once_makes_one() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let c = Compliance::new(db.pool.clone());
    let ada = Uuid::now_v7();
    let (a, b) = tokio::join!(c.request_export(ada, 30), c.request_export(ada, 30));
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(a.0.id, b.0.id);
    assert!(a.1 ^ b.1);
    assert_eq!(c.requests(ada, 20).await.unwrap().len(), 1);
    db.drop().await;
}
