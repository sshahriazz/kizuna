//! Workers against a real PostgreSQL: a panic or a timeout is a failed
//! attempt, a job cut off by its node stopping runs again on the next one,
//! and the upkeep's cron heartbeat ticks.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use common::{TestDb, kind};
use kizuna_kernel::LongLived as _;
use kizuna_module_jobs::{Failure, Handlers, Jobs, Kind, New, Queue, Worker};
use uuid::Uuid;

const QUEUE: Queue = Queue {
    name: "default",
    concurrency: 2,
    per_second: None,
};

/// Turns `worker` until job `id` is in `state` after at least one attempt
/// (at most 10 s).
async fn until(db: &TestDb, worker: &mut Worker, id: Uuid, state: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let (now, attempt, _) = db.job(id).await;
        if now == state && attempt > 0 {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "job never got {state}"
        );
        // A turn ends within about a second (its poll); never cut one
        // short, or a claim could be lost mid-query.
        worker.turn().await;
    }
}

#[tokio::test]
async fn a_panicking_handler_fails_its_attempt_and_the_retry_runs() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let flaky = kind("test.flaky", 3);
    let runs = Arc::new(AtomicU32::new(0));
    let counted = runs.clone();
    let handlers = Handlers::new().on(flaky, move |job| {
        let counted = counted.clone();
        async move {
            assert_eq!(job.args, r#"{"x": 1}"#);
            if counted.fetch_add(1, Ordering::SeqCst) == 0 {
                panic!("first time unlucky");
            }
            Ok(())
        }
    });
    let jobs = Jobs::new(db.pool.clone(), "n");
    let mut worker = jobs.worker(QUEUE, Arc::new(handlers));
    let id = jobs
        .enqueue(&New::of(flaky).args(r#"{"x":1}"#))
        .await
        .unwrap()
        .unwrap()
        .id;
    until(&db, &mut worker, id, "available").await;
    let (_, attempt, error) = db.job(id).await;
    assert_eq!(attempt, 1);
    assert_eq!(error.as_deref(), Some("panicked: first time unlucky"));
    // Skip the backoff; the worker carries on and the retry completes.
    sqlx::query("UPDATE jobs.jobs SET run_at = now()")
        .execute(&db.pool)
        .await
        .unwrap();
    until(&db, &mut worker, id, "completed").await;
    assert_eq!(db.job(id).await.1, 2);
    assert_eq!(runs.load(Ordering::SeqCst), 2);
    db.drop().await;
}

#[tokio::test]
async fn a_slow_handler_times_out_and_a_failure_can_discard_at_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let slow = Kind {
        timeout: Duration::from_millis(50),
        ..kind("test.slow", 1)
    };
    let hopeless = kind("test.hopeless", 5);
    let handlers = Handlers::new()
        .on(slow, |_| async {
            tokio::time::sleep(Duration::from_secs(60)).await;
            Ok(())
        })
        .on(hopeless, |_| async {
            Err(Failure::discard("its message is gone"))
        });
    let jobs = Jobs::new(db.pool.clone(), "n");
    let mut worker = jobs.worker(QUEUE, Arc::new(handlers));
    let a = jobs.enqueue(&New::of(slow)).await.unwrap().unwrap().id;
    let b = jobs.enqueue(&New::of(hopeless)).await.unwrap().unwrap().id;
    // A kind this node has no handler for is retried (a newer node may).
    let unknown = jobs
        .enqueue(&New::of(kind("test.unknown", 2)))
        .await
        .unwrap()
        .unwrap()
        .id;
    until(&db, &mut worker, a, "discarded").await;
    until(&db, &mut worker, b, "discarded").await;
    until(&db, &mut worker, unknown, "available").await;
    assert_eq!(db.job(a).await.2.as_deref(), Some("timed out after 50 ms"));
    assert_eq!(
        db.job(b).await,
        ("discarded".into(), 1, Some("its message is gone".into()))
    );
    assert_eq!(
        db.job(unknown).await.2.as_deref(),
        Some("no handler for kind test.unknown on this node")
    );
    db.drop().await;
}

#[tokio::test]
async fn a_job_cut_off_when_its_node_stopped_runs_again_after_the_restart() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let work = kind("test.work", 3);
    let runs = Arc::new(AtomicU32::new(0));
    let first_node = {
        let runs = runs.clone();
        Handlers::new().on(work, move |_| {
            let runs = runs.clone();
            async move {
                runs.fetch_add(1, Ordering::SeqCst);
                // Hangs until its node goes away.
                std::future::pending::<()>().await;
                Ok(())
            }
        })
    };
    let jobs = Jobs::new(db.pool.clone(), "node-1");
    let mut worker = jobs.worker(QUEUE, Arc::new(first_node));
    let id = jobs.enqueue(&New::of(work)).await.unwrap().unwrap().id;
    until(&db, &mut worker, id, "running").await;
    while runs.load(Ordering::SeqCst) == 0 {
        worker.turn().await;
    }
    assert_eq!(worker.running(), 1);
    // The node stops mid-job: its tasks go, the job stays running…
    drop(worker);
    assert_eq!(db.job(id).await.0, "running");
    // …until its lease runs out and the restarted node's upkeep rescues it.
    db.expire_leases().await;
    let restarted = Jobs::new(db.pool.clone(), "node-1b");
    let done = Arc::new(AtomicU32::new(0));
    let finishing = done.clone();
    let handlers = Arc::new(Handlers::new().on(work, move |job| {
        let finishing = finishing.clone();
        async move {
            assert_eq!(job.attempt, 2);
            finishing.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }));
    let mut upkeep = restarted.upkeep(handlers.clone(), Vec::new());
    upkeep.step().await;
    let mut worker = restarted.worker(QUEUE, handlers);
    until(&db, &mut worker, id, "completed").await;
    assert_eq!(done.load(Ordering::SeqCst), 1);
    let shown = kizuna_module_jobs::ops::show(&db.pool, id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(shown.errors.len(), 1);
    assert_eq!(shown.errors[0].2, kizuna_module_jobs::LOST);
    db.drop().await;
}

#[tokio::test]
async fn the_heartbeat_ticks_through_cron_and_the_default_queue() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let jobs = Jobs::new(db.pool.clone(), "n");
    let handlers =
        Arc::new(Handlers::new().on(kizuna_module_jobs::HEARTBEAT, kizuna_module_jobs::heartbeat));
    let mut upkeep = jobs.upkeep(handlers.clone(), vec![kizuna_module_jobs::HEARTBEAT_CRON]);
    upkeep.step().await;
    // Pretend the minute came round.
    sqlx::query("UPDATE jobs.cron SET next_at = now() - interval '1 second'")
        .execute(&db.pool)
        .await
        .unwrap();
    let mut upkeep = jobs.upkeep(handlers.clone(), vec![kizuna_module_jobs::HEARTBEAT_CRON]);
    upkeep.step().await;
    let listed = kizuna_module_jobs::ops::list(&db.pool, &Default::default(), 10)
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].kind, "jobs.heartbeat");
    let mut worker = jobs.worker(QUEUE, handlers);
    until(&db, &mut worker, listed[0].id, "completed").await;
    db.drop().await;
}
