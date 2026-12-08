//! Account erasure requests and the erasure ledger (slice 14.2) against a
//! real PostgreSQL 18 (`KIZUNA_TEST_DATABASE_URL`; skipped without it).

use kizuna_module_compliance::{
    Compliance, Kind, LedgerEntry, OVERDUE_AFTER_HOURS, SUBJECT_HMAC_SHA256, Status, USER_ERASURE,
};
use uuid::Uuid;

mod common;
use common::TestDb;

/// One at a time; undone only while waiting; due only after its grace
/// period; completed once.
#[tokio::test]
async fn an_erasure_waits_can_be_undone_and_runs_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let c = Compliance::new(db.pool.clone());
    let ada = Uuid::now_v7();

    let mut tx = db.pool.begin().await.unwrap();
    let (first, new) = Compliance::request_erasure_in(&mut tx, ada, 30, 30)
        .await
        .unwrap();
    let (again, again_new) = Compliance::request_erasure_in(&mut tx, ada, 30, 30)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(new && !again_new);
    assert_eq!(again.id, first.id);
    assert_eq!(
        (first.kind, first.status),
        (Kind::Erasure, Status::GracePeriod)
    );
    let grace = first.grace_ends_at_ms.unwrap() - first.requested_at_ms;
    assert!((grace - 30 * 86_400_000).abs() < 60_000);
    // Not due yet.
    assert_eq!(c.start_erasure(first.id).await.unwrap(), None);

    let mut conn = db.pool.acquire().await.unwrap();
    let undone = Compliance::cancel_erasure_in(&mut conn, ada)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(undone.status, Status::Cancelled);
    assert!(
        Compliance::cancel_erasure_in(&mut conn, ada)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        c.latest_erasure(ada).await.unwrap().unwrap().status,
        Status::Cancelled
    );

    let (second, _) = Compliance::request_erasure_in(&mut conn, ada, 0, 30)
        .await
        .unwrap();
    assert_ne!(second.id, first.id);
    // The undone one never runs; the due one does, and again on a retry.
    assert_eq!(c.start_erasure(first.id).await.unwrap(), None);
    assert_eq!(c.start_erasure(second.id).await.unwrap(), Some(ada));
    assert_eq!(c.start_erasure(second.id).await.unwrap(), Some(ada));
    assert!(
        Compliance::cancel_erasure_in(&mut conn, ada)
            .await
            .unwrap()
            .is_none(),
        "too late to undo"
    );
    let done = c.erasure_done(second.id, &[7; 32]).await.unwrap().unwrap();
    assert_eq!(done.status, Status::Completed);
    assert!(c.erasure_done(second.id, &[7; 32]).await.unwrap().is_none());
    assert_eq!(c.start_erasure(second.id).await.unwrap(), None);
    drop(conn);
    db.drop().await;
}

/// One entry per erasure: a second with its id changes nothing; read back
/// whole, oldest first.
#[tokio::test]
async fn the_ledger_keeps_one_entry_per_erasure() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let c = Compliance::new(db.pool.clone());
    let entry = LedgerEntry {
        id: Uuid::now_v7(),
        key_ids: vec![Uuid::now_v7(), Uuid::now_v7()],
        reason: USER_ERASURE.into(),
        subject_ref: vec![1; 32],
        subject_form: SUBJECT_HMAC_SHA256.into(),
        executed_at_ms: 1_765_000_000_000,
    };
    let mut conn = db.pool.acquire().await.unwrap();
    assert!(
        Compliance::record_erasure_in(&mut conn, &entry)
            .await
            .unwrap()
    );
    let repeat = LedgerEntry {
        key_ids: Vec::new(),
        ..entry.clone()
    };
    assert!(
        !Compliance::record_erasure_in(&mut conn, &repeat)
            .await
            .unwrap()
    );
    assert_eq!(c.ledger_entry(entry.id).await.unwrap(), Some(entry.clone()));
    assert_eq!(c.ledger().await.unwrap(), std::slice::from_ref(&entry));
    // Not personal data: a subject that isn't a 32-byte hash is refused,
    // and so is a form that isn't known.
    let bad = LedgerEntry {
        id: Uuid::now_v7(),
        subject_ref: vec![1; 16],
        ..entry.clone()
    };
    assert!(
        Compliance::record_erasure_in(&mut conn, &bad)
            .await
            .is_err()
    );
    let unknown = LedgerEntry {
        id: Uuid::now_v7(),
        subject_form: "md5".into(),
        ..entry
    };
    assert!(
        Compliance::record_erasure_in(&mut conn, &unknown)
            .await
            .is_err()
    );
    drop(conn);
    db.drop().await;
}

/// An erasure still waiting or running a day after its grace period ended
/// (its job gave up) is overdue; one just due, or done, isn't.
#[tokio::test]
async fn an_erasure_that_gave_up_is_counted_overdue() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let c = Compliance::new(db.pool.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    let mut conn = db.pool.acquire().await.unwrap();
    let (stuck, _) = Compliance::request_erasure_in(&mut conn, ada, 0, 30)
        .await
        .unwrap();
    let (fresh, _) = Compliance::request_erasure_in(&mut conn, bo, 0, 30)
        .await
        .unwrap();
    assert_eq!(c.start_erasure(stuck.id).await.unwrap(), Some(ada));
    assert_eq!(c.overdue_erasures().await.unwrap(), 0, "just due");

    let back = |id: Uuid, hours: i32| {
        sqlx::query(
            "UPDATE compliance.dsr_requests
             SET grace_ends_at = now() - make_interval(hours => $2) WHERE id = $1",
        )
        .bind(id)
        .bind(hours)
    };
    back(stuck.id, OVERDUE_AFTER_HOURS + 1)
        .execute(&mut *conn)
        .await
        .unwrap();
    back(fresh.id, OVERDUE_AFTER_HOURS - 1)
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(c.overdue_erasures().await.unwrap(), 1);
    c.erasure_done(stuck.id, &[7; 32]).await.unwrap().unwrap();
    assert_eq!(c.overdue_erasures().await.unwrap(), 0, "done");
    drop(conn);
    db.drop().await;
}
