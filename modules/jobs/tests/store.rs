//! The queue against a real PostgreSQL (18+): transactional enqueue,
//! unique jobs, claim order, `SKIP LOCKED`, retries, the rescue, cron and
//! the prune.
#![allow(clippy::unwrap_used)]

mod common;

use std::time::Duration;

use common::{TestDb, kind};
use kizuna_module_jobs::{
    Cron, Error, Jobs, LOST, New, cancel_in, claim, complete, enqueue_in, extend, fail, ops, prune,
    reschedule_in, rescue, tick,
};

const A: kizuna_module_jobs::Kind = kind("test.a", 3);

#[tokio::test]
async fn a_job_enqueued_in_a_rolled_back_transaction_never_exists() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let mut tx = db.pool.begin().await.unwrap();
    let job = enqueue_in(&mut tx, &New::of(A)).await.unwrap().unwrap();
    // Inside the transaction it is there.
    let inside: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs.jobs")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(inside, 1);
    tx.rollback().await.unwrap();
    assert_eq!(db.total().await, 0);
    assert!(
        claim(&db.pool, "default", 10, "n")
            .await
            .unwrap()
            .is_empty()
    );

    let mut tx = db.pool.begin().await.unwrap();
    let kept = enqueue_in(&mut tx, &New::of(A).args(r#"{"message":"m"}"#))
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    assert_ne!(kept.id, job.id);
    assert_eq!(kept.queue, "default");
    let claimed = claim(&db.pool, "default", 10, "n").await.unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].args, r#"{"message": "m"}"#);
    // Arguments are a JSON object (of IDs), nothing else.
    let mut conn = db.pool.acquire().await.unwrap();
    assert_eq!(
        enqueue_in(&mut conn, &New::of(A).args("[1]")).await,
        Err(Error::Invalid("job arguments must be a JSON object"))
    );
    drop(conn);
    db.drop().await;
}

#[tokio::test]
async fn one_pending_job_per_unique_key_which_can_be_moved_or_cancelled() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    let first = jobs.enqueue(&New::of(A).unique("m1")).await.unwrap();
    assert!(first.is_some());
    assert_eq!(jobs.enqueue(&New::of(A).unique("m1")).await.unwrap(), None);
    // Another key, or another kind with the key, is its own job.
    assert!(
        jobs.enqueue(&New::of(A).unique("m2"))
            .await
            .unwrap()
            .is_some()
    );
    let b = kind("test.b", 1);
    assert!(
        jobs.enqueue(&New::of(b).unique("m1"))
            .await
            .unwrap()
            .is_some()
    );

    // Moved: no longer due now.
    let mut conn = db.pool.acquire().await.unwrap();
    let later = first.unwrap().run_at_ms + 3_600_000;
    assert!(reschedule_in(&mut conn, A.name, "m1", later).await.unwrap());
    assert!(
        !reschedule_in(&mut conn, A.name, "nope", later)
            .await
            .unwrap()
    );
    let due: Vec<_> = claim(&db.pool, "default", 10, "n")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.kind)
        .collect();
    assert_eq!(due, ["test.a", "test.b"]);

    // Cancelled: a new one with the key may be enqueued.
    assert!(cancel_in(&mut conn, A.name, "m1").await.unwrap());
    assert!(!cancel_in(&mut conn, A.name, "m1").await.unwrap());
    drop(conn);
    assert!(
        jobs.enqueue(&New::of(A).unique("m1"))
            .await
            .unwrap()
            .is_some()
    );
    // While a job with the key is running, it still counts as pending.
    assert_eq!(jobs.enqueue(&New::of(A).unique("m2")).await.unwrap(), None);
    db.drop().await;
}

#[tokio::test]
async fn jobs_are_claimed_by_priority_then_due_time_and_never_early() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    let late = jobs.enqueue(&New::of(A)).await.unwrap().unwrap();
    let urgent = jobs
        .enqueue(&New::of(A).priority(-1))
        .await
        .unwrap()
        .unwrap();
    let next = jobs.enqueue(&New::of(A)).await.unwrap().unwrap();
    let future = jobs
        .enqueue(&New::of(A).after(Duration::from_secs(3_600)))
        .await
        .unwrap()
        .unwrap();
    let other_queue = kizuna_module_jobs::Kind {
        queue: "media",
        ..A
    };
    jobs.enqueue(&New::of(other_queue)).await.unwrap().unwrap();
    let mut order = Vec::new();
    while let Some(c) = claim(&db.pool, "default", 1, "n").await.unwrap().pop() {
        assert_eq!(c.attempt, 1);
        order.push(c.id);
    }
    assert_eq!(order, [urgent.id, late.id, next.id]);
    assert!(future.run_at_ms > late.run_at_ms + 3_500_000);
    assert_eq!(db.count("available").await, 2);
    db.drop().await;
}

#[tokio::test]
async fn claimers_skip_jobs_another_holds_and_never_share_one() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    for _ in 0..20 {
        jobs.enqueue(&New::of(A)).await.unwrap();
    }
    // Another worker is part way through claiming the five oldest.
    let mut held = db.pool.begin().await.unwrap();
    let locked: Vec<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM jobs.jobs ORDER BY id LIMIT 5 FOR UPDATE")
            .fetch_all(&mut *held)
            .await
            .unwrap();
    let got = claim(&db.pool, "default", 5, "b").await.unwrap();
    assert_eq!(got.len(), 5);
    assert!(got.iter().all(|c| !locked.contains(&c.id)));
    held.rollback().await.unwrap();

    // Two at once take disjoint jobs, together all of them.
    let (x, y) = tokio::join!(
        claim(&db.pool, "default", 10, "x"),
        claim(&db.pool, "default", 10, "y")
    );
    let mut all: Vec<_> = x
        .unwrap()
        .into_iter()
        .chain(y.unwrap())
        .map(|c| c.id)
        .collect();
    all.extend(got.iter().map(|c| c.id));
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 20);
    assert_eq!(db.count("running").await, 20);
    db.drop().await;
}

#[tokio::test]
async fn a_failed_job_is_retried_until_its_last_attempt_then_discarded() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    let two = kind("test.two", 2);
    let id = jobs.enqueue(&New::of(two)).await.unwrap().unwrap().id;
    let c = claim(&db.pool, "default", 1, "n").await.unwrap().remove(0);
    // Only the attempt that is running may end it.
    assert!(!complete(&db.pool, id, 2).await.unwrap());
    let state = fail(&db.pool, id, 1, "boom", Duration::from_secs(60), false)
        .await
        .unwrap();
    assert_eq!(state.as_deref(), Some("available"));
    assert_eq!(
        db.job(id).await,
        ("available".into(), 1, Some("boom".into()))
    );
    // Waits out its backoff.
    assert!(claim(&db.pool, "default", 1, "n").await.unwrap().is_empty());
    sqlx::query("UPDATE jobs.jobs SET run_at = now()")
        .execute(&db.pool)
        .await
        .unwrap();
    let again = claim(&db.pool, "default", 1, "n").await.unwrap().remove(0);
    assert_eq!((again.id, again.attempt), (c.id, 2));
    let state = fail(&db.pool, id, 2, "boom again", Duration::ZERO, false)
        .await
        .unwrap();
    assert_eq!(state.as_deref(), Some("discarded"));
    // Already ended: nothing more.
    assert_eq!(
        fail(&db.pool, id, 2, "late", Duration::ZERO, false)
            .await
            .unwrap(),
        None
    );
    let shown = ops::show(&db.pool, id).await.unwrap().unwrap();
    assert_eq!(shown.summary.state, "discarded");
    let errors: Vec<_> = shown
        .errors
        .iter()
        .map(|(a, _, e)| (*a, e.as_str()))
        .collect();
    assert_eq!(errors, [(1, "boom"), (2, "boom again")]);

    // Failed for good: discarded at once.
    let id = jobs.enqueue(&New::of(A)).await.unwrap().unwrap().id;
    claim(&db.pool, "default", 1, "n").await.unwrap();
    let state = fail(&db.pool, id, 1, "gone", Duration::ZERO, true)
        .await
        .unwrap();
    assert_eq!(state.as_deref(), Some("discarded"));

    // A retry gives it one more attempt; a pending duplicate refuses it.
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        ops::retry(&mut tx, id).await.unwrap().as_deref(),
        Some("test.a")
    );
    tx.commit().await.unwrap();
    assert_eq!(db.job(id).await.0, "available");
    let mut tx = db.pool.begin().await.unwrap();
    assert_eq!(
        ops::end(&mut tx, id, false).await.unwrap().as_deref(),
        Some("test.a")
    );
    assert_eq!(ops::end(&mut tx, id, true).await.unwrap(), None);
    tx.commit().await.unwrap();
    assert_eq!(db.job(id).await.0, "cancelled");
    jobs.enqueue(&New::of(two).unique("k"))
        .await
        .unwrap()
        .unwrap();
    let dup = jobs
        .enqueue(&New::of(two).unique("k2"))
        .await
        .unwrap()
        .unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    ops::end(&mut tx, dup.id, true).await.unwrap();
    sqlx::query("UPDATE jobs.jobs SET unique_key = 'k' WHERE id = $1")
        .bind(dup.id)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(ops::retry(&mut tx, dup.id).await, Err(Error::Duplicate));
    drop(tx);
    let listed = ops::list(&db.pool, &ops::Filter::default(), 10)
        .await
        .unwrap();
    assert_eq!(listed.len(), 4);
    assert_eq!(listed[0].id, dup.id);
    let counts = ops::counts(&db.pool).await.unwrap();
    assert!(counts.contains(&("default".into(), "discarded".into(), 1)));
    db.drop().await;
}

#[tokio::test]
async fn a_job_whose_node_stopped_mid_job_is_put_back_and_runs_again() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    let id = jobs.enqueue(&New::of(A)).await.unwrap().unwrap().id;
    let once = kind("test.once", 1);
    let lost_for_good = jobs.enqueue(&New::of(once)).await.unwrap().unwrap().id;
    let claimed = claim(&db.pool, "default", 10, "dead-node").await.unwrap();
    assert_eq!(claimed.len(), 2);
    // A live lease is kept, and its worker can extend it.
    assert!(rescue(&db.pool, 100).await.unwrap().is_empty());
    assert_eq!(
        extend(&db.pool, &[id, lost_for_good], "dead-node")
            .await
            .unwrap(),
        2
    );
    assert_eq!(extend(&db.pool, &[id], "other-node").await.unwrap(), 0);
    // The node stops: its leases run out.
    db.expire_leases().await;
    let mut rescued = rescue(&db.pool, 100).await.unwrap();
    rescued.sort_by(|a, b| a.kind.cmp(&b.kind));
    assert_eq!(rescued.len(), 2);
    assert_eq!(
        (rescued[0].kind.as_str(), rescued[0].discarded),
        ("test.a", false)
    );
    assert_eq!(
        (rescued[1].kind.as_str(), rescued[1].discarded),
        ("test.once", true)
    );
    assert_eq!(db.job(id).await, ("available".into(), 1, Some(LOST.into())));
    assert_eq!(db.job(lost_for_good).await.0, "discarded");
    // The old node's late answer is refused; a new claim runs it again.
    assert!(!complete(&db.pool, id, 1).await.unwrap());
    let again = claim(&db.pool, "default", 10, "new-node").await.unwrap();
    assert_eq!((again.len(), again[0].id, again[0].attempt), (1, id, 2));
    assert!(complete(&db.pool, id, 2).await.unwrap());
    assert_eq!(db.job(id).await.0, "completed");
    db.drop().await;
}

const EVERY_MINUTE: Cron = Cron {
    name: "test.cron",
    every: Duration::from_secs(60),
    kind: kind("test.tick", 1),
};

#[tokio::test]
async fn a_cron_entry_is_enqueued_once_per_tick_across_nodes() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let a = Jobs::new(db.pool.clone(), "a");
    let b = Jobs::new(db.pool.clone(), "b");
    // New: first due at the next whole minute.
    let wait = tick(&a, &[EVERY_MINUTE]).await.unwrap();
    assert!(wait <= Duration::from_secs(60));
    assert_eq!(db.total().await, 0);
    // Due now: both nodes try, one enqueues.
    for _ in 0..3 {
        sqlx::query("UPDATE jobs.cron SET next_at = now() - interval '1 second'")
            .execute(&db.pool)
            .await
            .unwrap();
        let (x, y) = tokio::join!(tick(&a, &[EVERY_MINUTE]), tick(&b, &[EVERY_MINUTE]));
        x.unwrap();
        y.unwrap();
        // A tick still pending isn't doubled.
        assert_eq!(db.count("available").await, 1);
    }
    let next_at_is_aligned: bool = sqlx::query_scalar(
        "SELECT extract(second FROM next_at) = 0 AND next_at > now() FROM jobs.cron",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(next_at_is_aligned);
    let c = claim(&db.pool, "default", 1, "a").await.unwrap().remove(0);
    assert_eq!(c.kind, "test.tick");
    complete(&db.pool, c.id, 1).await.unwrap();
    sqlx::query("UPDATE jobs.cron SET next_at = now() - interval '1 second'")
        .execute(&db.pool)
        .await
        .unwrap();
    tick(&b, &[EVERY_MINUTE]).await.unwrap();
    assert_eq!(db.count("available").await, 1);
    assert_eq!(db.count("completed").await, 1);
    db.drop().await;
}

#[tokio::test]
async fn finished_jobs_are_pruned_after_their_keep() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    for _ in 0..6 {
        jobs.enqueue(&New::of(A)).await.unwrap();
    }
    // completed 8 days ago, cancelled 8 days ago, discarded 8 and 31 days
    // ago, completed just now, one waiting.
    sqlx::query(
        "WITH n AS (SELECT id, row_number() OVER (ORDER BY id) AS i FROM jobs.jobs)
         UPDATE jobs.jobs j SET
           state = (ARRAY['completed','cancelled','discarded','discarded','completed','available'])[n.i::int],
           finished_at = (ARRAY[now() - interval '8 days', now() - interval '8 days',
                                now() - interval '8 days', now() - interval '31 days',
                                now(), NULL])[n.i::int]
         FROM n WHERE j.id = n.id",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO jobs.errors (job_id, attempt, error) SELECT id, 1, 'x' FROM jobs.jobs",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(prune(&db.pool, 2).await.unwrap(), 2);
    assert_eq!(prune(&db.pool, 100).await.unwrap(), 1);
    assert_eq!(prune(&db.pool, 100).await.unwrap(), 0);
    assert_eq!(db.total().await, 3);
    assert_eq!(db.count("discarded").await, 1);
    let errors: i64 = sqlx::query_scalar("SELECT count(*) FROM jobs.errors")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(errors, 3);
    db.drop().await;
}
