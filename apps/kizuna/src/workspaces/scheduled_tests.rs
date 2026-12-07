//! Scheduled messages (slice 7.5) against a real PostgreSQL and SpiceDB,
//! as the workspace tests, with an in-memory KEK standing in for OpenBao
//! Transit, and the durable job run by a real worker.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as contract, scheduled as sch};
use kizuna_module_crypto::testing::FakeKek;
use kizuna_module_crypto::{Kek, KeyCacheConfig, Keys};
use kizuna_module_jobs::{Failure, Handlers, Job, Jobs, Queue};
use uuid::Uuid;

use super::super::tests::{World, relay_all, service};
use super::super::{Error, Workspaces};
use super::{Ran, SEND_SCHEDULED, job_id_of, now_ms};

const QUEUE: Queue = Queue {
    name: "default",
    concurrency: 2,
    per_second: None,
};

fn schedule(channel: &[u8], text: &str, send_at_ms: i64) -> sch::ScheduleMessage {
    sch::ScheduleMessage {
        channel_id: channel.to_vec(),
        body: Some(contract::Body {
            text: text.into(),
            rich: None,
        }),
        send_at_ms,
    }
}

/// The messages of `channel` that say `text`, as `who` reads them.
async fn said(w: &Workspaces, who: Uuid, channel: &[u8], text: &str) -> usize {
    w.fetch_history(
        who,
        &contract::FetchHistory {
            channel_id: channel.to_vec(),
            ..contract::FetchHistory::default()
        },
    )
    .await
    .unwrap()
    .messages
    .iter()
    .filter(|m| m.body.as_ref().is_some_and(|b| b.text == text))
    .count()
}

/// The job of scheduled message `id`: (state, args, `run_at` in ms).
async fn job(world: &World, id: &[u8]) -> (String, String, i64) {
    sqlx::query_as(
        "SELECT state, args::text, (extract(epoch FROM run_at) * 1000)::int8
         FROM jobs.jobs WHERE kind = $1 AND unique_key = $2",
    )
    .bind(SEND_SCHEDULED.name)
    .bind(Uuid::from_slice(id).unwrap().to_string())
    .fetch_one(&world.pool)
    .await
    .unwrap()
}

/// Makes the job of `id` due now.
async fn due(world: &World, id: &[u8]) {
    sqlx::query("UPDATE jobs.jobs SET run_at = now() WHERE kind = $1 AND unique_key = $2")
        .bind(SEND_SCHEDULED.name)
        .bind(Uuid::from_slice(id).unwrap().to_string())
        .execute(&world.pool)
        .await
        .unwrap();
}

/// The job's handler as the server has it, recording what each run did.
fn handlers(w: &Workspaces, ran: &Arc<Mutex<Vec<Ran>>>) -> Arc<Handlers> {
    let (w, ran) = (w.clone(), ran.clone());
    Arc::new(Handlers::new().on(SEND_SCHEDULED, move |job: Job| {
        let (w, ran) = (w.clone(), ran.clone());
        async move {
            let id = job_id_of(&job.args).ok_or_else(|| Failure::discard("args"))?;
            let done = w
                .send_scheduled(id, job.attempt >= job.max_attempts)
                .await
                .map_err(Failure::retry)?;
            ran.lock().unwrap().push(done);
            Ok(())
        }
    }))
}

/// Runs `node`'s worker until the job of `id` is finished.
async fn run_until_done(world: &World, node: &Jobs, handlers: Arc<Handlers>, id: &[u8]) {
    let mut worker = node.worker(QUEUE, handlers);
    for _ in 0..100 {
        let _ = worker.turn().await;
        if job(world, id).await.0 == "completed" && worker.running() == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the job didn't finish: {:?}", job(world, id).await);
}

/// The done-check: a message scheduled, its node stopped mid-job (the job
/// claimed, its lease run out), and a new node's worker sends it at its
/// time, once; run again (an operator's retry), it sends nothing more.
/// Its body is never in the job or in the clear.
#[tokio::test]
async fn a_scheduled_message_is_sent_once_after_a_restart() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let at = now_ms() + 120_000;
    let kept = w
        .schedule_message(ada, &schedule(&general, "see you later", at))
        .await
        .unwrap()
        .scheduled
        .unwrap();
    assert_eq!(kept.status(), sch::ScheduledStatus::Scheduled);
    assert_eq!(kept.send_at_ms, at);
    let (state, args, run_at) = job(&world, &kept.id).await;
    assert_eq!(state, "available");
    assert!((run_at - at).abs() <= 1, "the job runs at its time");
    assert!(!args.contains("later"), "nothing of the body in the job");
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT body_ct FROM messaging.scheduled_messages WHERE id = $1")
            .bind(Uuid::from_slice(&kept.id).unwrap())
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert!(!stored.windows(5).any(|win| win == b"later"), "sealed");
    // Listed, opened, for its author.
    let waiting = w.fetch_scheduled(ada).await.unwrap().scheduled;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].body.as_ref().unwrap().text, "see you later");

    // The first node claims it at its time, and stops before running it.
    due(&world, &kept.id).await;
    let first = Jobs::new(world.pool.clone(), "node-a:1");
    let claimed = kizuna_module_jobs::claim(first.pool(), "default", 10, first.node())
        .await
        .unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(said(&w, ada, &general, "see you later").await, 0);
    sqlx::query(
        "UPDATE jobs.jobs SET locked_until = now() - interval '1 second' WHERE state = 'running'",
    )
    .execute(&world.pool)
    .await
    .unwrap();

    // A new node: its upkeep rescues the job, its worker sends it.
    let second = Jobs::new(world.pool.clone(), "node-b:2");
    let rescued = kizuna_module_jobs::rescue(second.pool(), 100)
        .await
        .unwrap();
    assert_eq!(rescued.len(), 1);
    assert!(!rescued[0].discarded);
    let ran = Arc::new(Mutex::new(Vec::new()));
    run_until_done(&world, &second, handlers(&w, &ran), &kept.id).await;
    assert_eq!(said(&w, ada, &general, "see you later").await, 1);
    assert!(matches!(ran.lock().unwrap().as_slice(), [Ran::Sent { .. }]));
    let Ran::Sent { posted, event, .. } = ran.lock().unwrap()[0].clone() else {
        unreachable!();
    };
    assert_eq!(posted.message.author_id, super::super::messages::bytes(ada));
    let sent = event.scheduled.unwrap();
    assert_eq!(sent.status(), sch::ScheduledStatus::Sent);
    assert_eq!(sent.message_id, posted.message.id);
    assert!(w.fetch_scheduled(ada).await.unwrap().scheduled.is_empty());

    // Run again (an operator's retry): nothing more is sent.
    let job_id: Uuid =
        sqlx::query_scalar("SELECT job_id FROM messaging.scheduled_messages WHERE id = $1")
            .bind(Uuid::from_slice(&kept.id).unwrap())
            .fetch_one(&world.pool)
            .await
            .unwrap();
    let mut conn = world.pool.acquire().await.unwrap();
    kizuna_module_jobs::ops::retry(&mut conn, job_id)
        .await
        .unwrap()
        .unwrap();
    drop(conn);
    run_until_done(&world, &second, handlers(&w, &ran), &kept.id).await;
    assert_eq!(said(&w, ada, &general, "see you later").await, 1, "once");
    assert!(matches!(ran.lock().unwrap().last(), Some(Ran::Nothing)));
    world.finish().await;
}

/// Two runs at once send it once; rescheduling moves its job; a cancelled
/// one is never sent and can't be moved; another person can't touch it;
/// bad times and channels are refused.
#[tokio::test]
async fn scheduled_messages_move_cancel_and_race() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let (ada, stranger) = (Uuid::now_v7(), Uuid::now_v7());
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let at = now_ms() + 300_000;

    // Moved: the row and its job.
    let one = w
        .schedule_message(ada, &schedule(&general, "racing", at))
        .await
        .unwrap()
        .scheduled
        .unwrap();
    let moved = w
        .reschedule_message(
            ada,
            &sch::RescheduleMessage {
                id: one.id.clone(),
                send_at_ms: at + 60_000,
            },
        )
        .await
        .unwrap()
        .scheduled
        .unwrap();
    assert_eq!(moved.send_at_ms, at + 60_000);
    assert_eq!(moved.body.unwrap().text, "racing");
    assert!((job(&world, &one.id).await.2 - (at + 60_000)).abs() <= 1);
    // Not someone else's to move or cancel.
    assert!(matches!(
        w.reschedule_message(
            stranger,
            &sch::RescheduleMessage {
                id: one.id.clone(),
                send_at_ms: at
            }
        )
        .await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        w.cancel_scheduled_message(
            stranger,
            &sch::CancelScheduledMessage { id: one.id.clone() }
        )
        .await,
        Err(Error::NotFound(_))
    ));

    // Two runs at once: one sends, the other finds it sent.
    let id = Uuid::from_slice(&one.id).unwrap();
    let (a, b) = tokio::join!(w.send_scheduled(id, false), w.send_scheduled(id, false));
    let sent = [a.unwrap(), b.unwrap()]
        .iter()
        .filter(|r| matches!(r, Ran::Sent { .. }))
        .count();
    assert_eq!(sent, 1);
    assert_eq!(said(&w, ada, &general, "racing").await, 1);
    // Sent: too late to move or cancel.
    assert!(matches!(
        w.cancel_scheduled_message(ada, &sch::CancelScheduledMessage { id: one.id.clone() })
            .await,
        Err(Error::NotFound(why)) if why == sch::NOT_SCHEDULED
    ));

    // Cancelled: its job too, and a run sends nothing.
    let two = w
        .schedule_message(ada, &schedule(&general, "never", at))
        .await
        .unwrap()
        .scheduled
        .unwrap();
    let cancelled = w
        .cancel_scheduled_message(ada, &sch::CancelScheduledMessage { id: two.id.clone() })
        .await
        .unwrap()
        .scheduled
        .unwrap();
    assert_eq!(cancelled.status(), sch::ScheduledStatus::Cancelled);
    assert_eq!(job(&world, &two.id).await.0, "cancelled");
    let two_id = Uuid::from_slice(&two.id).unwrap();
    assert_eq!(w.send_scheduled(two_id, false).await.unwrap(), Ran::Nothing);
    assert_eq!(said(&w, ada, &general, "never").await, 0);
    assert!(matches!(
        w.reschedule_message(
            ada,
            &sch::RescheduleMessage {
                id: two.id.clone(),
                send_at_ms: at
            }
        )
        .await,
        Err(Error::NotFound(_))
    ));

    // Refused: too soon, too late, someone who can't post there.
    for bad in [
        now_ms() + 1_000,
        now_ms() + sch::SEND_AT_MAX_AHEAD_MS + 60_000,
    ] {
        assert!(matches!(
            w.schedule_message(ada, &schedule(&general, "x", bad)).await,
            Err(Error::Invalid(why)) if why == sch::BAD_SEND_AT
        ));
    }
    assert!(matches!(
        w.schedule_message(stranger, &schedule(&general, "x", at))
            .await,
        Err(Error::Forbidden(sch::CANNOT_SCHEDULE))
    ));
    world.finish().await;
}

/// A message whose job gave up (its leases ran out on its last attempt,
/// so the upkeep discarded it) doesn't stay scheduled: the sweep fails it
/// (`FAILED_GAVE_UP`) and says to tell its author; one whose job still
/// waits is left alone, and a second sweep does nothing.
#[tokio::test]
async fn a_message_whose_job_gave_up_fails_in_the_sweep() {
    let Some(world) = World::new().await else {
        return;
    };
    let access = world.access().await;
    let kek: Arc<dyn Kek> = Arc::new(FakeKek::new());
    let w = service(&world, &access).with_keys(Some(Keys::new(
        world.pool.clone(),
        kek,
        KeyCacheConfig::default(),
    )));
    let ada = Uuid::now_v7();
    let made = w
        .create(ada, "Studio", directory::Kind::Team)
        .await
        .unwrap();
    relay_all(&access).await;
    let general = made.default_channel.as_ref().unwrap().id.clone();
    let at = now_ms() + 120_000;
    let mut ids = Vec::new();
    for text in ["given up", "still waiting"] {
        let kept = w
            .schedule_message(ada, &schedule(&general, text, at))
            .await
            .unwrap()
            .scheduled
            .unwrap();
        ids.push(kept.id);
    }
    assert!(w.sweep_scheduled().await.unwrap().is_empty(), "none due");

    // The first one's node claims its job on its last attempt and stops.
    due(&world, &ids[0]).await;
    let node = Jobs::new(world.pool.clone(), "node-a:1");
    let claimed = kizuna_module_jobs::claim(node.pool(), "default", 10, node.node())
        .await
        .unwrap();
    assert_eq!(claimed.len(), 1);
    sqlx::query(
        "UPDATE jobs.jobs SET attempt = max_attempts, locked_until = now() - interval '1 second'
         WHERE state = 'running'",
    )
    .execute(&world.pool)
    .await
    .unwrap();
    let rescued = kizuna_module_jobs::rescue(node.pool(), 100).await.unwrap();
    assert!(rescued.len() == 1 && rescued[0].discarded);
    assert_eq!(job(&world, &ids[0]).await.0, "discarded");

    // Both are past their time; the second's job still waits (retrying).
    sqlx::query("UPDATE messaging.scheduled_messages SET send_at = now() - interval '2 minutes'")
        .execute(&world.pool)
        .await
        .unwrap();
    let failed = w.sweep_scheduled().await.unwrap();
    assert_eq!(failed.len(), 1);
    let (author, event) = &failed[0];
    assert_eq!(*author, ada);
    let gone = event.scheduled.as_ref().unwrap();
    assert_eq!(gone.id, ids[0]);
    assert_eq!(gone.status(), sch::ScheduledStatus::Failed);
    assert_eq!(gone.failure, sch::FAILED_GAVE_UP);
    let waiting = w.fetch_scheduled(ada).await.unwrap().scheduled;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].id, ids[1]);
    assert!(w.sweep_scheduled().await.unwrap().is_empty(), "once");
    assert_eq!(said(&w, ada, &general, "given up").await, 0);
    world.finish().await;
}
