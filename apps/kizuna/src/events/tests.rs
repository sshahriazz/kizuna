//! The event bus (slice 2.5) against a real PostgreSQL
//! (`KIZUNA_TEST_DATABASE_URL`) and NATS with JetStream
//! (`KIZUNA_TEST_NATS_URL`, else a local one on 4222); skipped without
//! them. Each test has its own database and its own namespace of streams.
//! The NATS restart test starts its own `nats-server` (from `PATH`) and is
//! skipped without one.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_nats::header::NATS_MESSAGE_ID;
use kizuna_contract_events::{self as events, EventEnvelope, Message as _, StreamSpec};
use kizuna_kernel::{LongLived as _, Pace};
use kizuna_module_infra::{NewEvent, Outbox};
use sqlx::{Connection as _, Executor as _, PgPool};
use uuid::Uuid;

use super::cli;
use super::jetstream::Namespace;
use super::relay::RELAY;
use super::{Consumer, Delivered, EventBus, Failure, Handler, JetStream, Wake};

struct Db {
    admin: sqlx::postgres::PgConnectOptions,
    name: String,
    pool: PgPool,
}

impl Db {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var("KIZUNA_TEST_DATABASE_URL") else {
            eprintln!("KIZUNA_TEST_DATABASE_URL not set: skipping");
            return None;
        };
        let admin: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let name = format!("kizuna_test_{}", Uuid::now_v7().simple());
        let mut conn = sqlx::postgres::PgConnection::connect_with(&admin)
            .await
            .unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .await
            .unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_with(admin.clone().database(&name))
            .await
            .unwrap();
        kizuna_module_infra::migrate(&pool).await.unwrap();
        Some(Self { admin, name, pool })
    }

    async fn finish(self) {
        self.pool.close().await;
        let mut conn = sqlx::postgres::PgConnection::connect_with(&self.admin)
            .await
            .unwrap();
        conn.execute(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .await
        .unwrap();
    }
}

async fn nats_at(url: &str) -> Option<async_nats::Client> {
    async_nats::ConnectOptions::new()
        .connection_timeout(Duration::from_secs(1))
        .connect(url)
        .await
        .ok()
}

/// A JetStream in a namespace of its own, or `None` (skip).
async fn jetstream() -> Option<JetStream> {
    let url = std::env::var("KIZUNA_TEST_NATS_URL")
        .unwrap_or_else(|_| "nats://127.0.0.1:4222".to_owned());
    let Some(client) = nats_at(&url).await else {
        eprintln!("no NATS at {url}: skipping");
        return None;
    };
    let ns = Namespace::testing(&format!("t{}", &Uuid::now_v7().simple().to_string()[20..]));
    Some(JetStream::on(client, ns))
}

async fn drop_streams(js: &JetStream) {
    for spec in &events::STREAMS {
        let _ = js
            .context()
            .delete_stream(js.namespace().stream(spec))
            .await;
    }
}

fn envelope(id: Uuid, kind: &str) -> Vec<u8> {
    EventEnvelope {
        event_id: id.as_bytes().to_vec(),
        r#type: kind.into(),
        version: 1,
        ..EventEnvelope::default()
    }
    .encode_to_vec()
}

/// Writes `n` events in one transaction: messaging events on a few
/// channels and a conversation event now and then. Their ids, in order.
async fn write(pool: &PgPool, n: usize) -> Vec<Uuid> {
    let channels: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();
    let made: Vec<(Uuid, Uuid, String, Vec<u8>)> = (0..n)
        .map(|i| {
            let id = Uuid::now_v7();
            let channel = channels[i % channels.len()];
            let subject = if i % 10 == 0 {
                events::subject("conversation", "channel_updated")
            } else {
                events::messaging_subject(channel.as_bytes(), "message_created")
            };
            (id, channel, subject, envelope(id, "test.event"))
        })
        .collect();
    let rows: Vec<NewEvent<'_>> = made
        .iter()
        .enumerate()
        .map(|(i, (id, channel, subject, payload))| NewEvent {
            id: *id,
            aggregate: *channel,
            aggregate_seq: Some(i64::try_from(i).unwrap() + 1),
            subject,
            payload,
        })
        .collect();
    let mut tx = pool.begin().await.unwrap();
    Outbox::record_in(&mut tx, &rows).await.unwrap();
    tx.commit().await.unwrap();
    made.into_iter().map(|(id, ..)| id).collect()
}

/// Every `Nats-Msg-Id` in `spec`'s stream, in order.
async fn ids_in(js: &JetStream, spec: &StreamSpec) -> Vec<String> {
    let mut stream = js.stream(spec).await.unwrap();
    let state = stream.info().await.unwrap().state.clone();
    let mut out = Vec::new();
    if state.messages == 0 {
        return out;
    }
    for seq in state.first_sequence..=state.last_sequence {
        if let Ok(m) = stream.get_raw_message(seq).await {
            out.push(
                m.headers
                    .get(NATS_MESSAGE_ID)
                    .map(|v| v.as_str().to_owned())
                    .unwrap_or_default(),
            );
        }
    }
    out
}

/// Relays until the relay's cursor is past every event. (Events wait
/// while any older transaction in the cluster is open, other tests' too.)
async fn relay_all(bus: &EventBus) {
    let outbox = Outbox::new(bus.pool.clone());
    let mut relay = bus.relay();
    for _ in 0..400 {
        if relay.run_once().await.unwrap() == 0 {
            let lag = outbox.lag().await.unwrap();
            if lag.iter().any(|l| l.consumer == RELAY && l.behind == 0) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    panic!("the relay didn't finish");
}

/// Stopped anywhere in a batch (here: some of it published and the relay
/// killed before saving its place, then a run aborted part way), the relay
/// loses nothing and JetStream keeps each event once. Two relays never
/// run at once; the outbox is pruned behind the cursor.
#[tokio::test]
async fn the_relay_stopped_mid_batch_loses_and_repeats_nothing() {
    let Some(db) = Db::new().await else { return };
    let Some(js) = jetstream().await else {
        db.finish().await;
        return;
    };
    let bus = EventBus::new(db.pool.clone(), js.clone());
    let mut written = write(&db.pool, 700).await;
    written.extend(write(&db.pool, 500).await);

    // Killed after publishing part of a batch, before saving its place.
    js.ensure_streams().await.unwrap();
    let outbox = Outbox::new(db.pool.clone());
    let mut first = Vec::new();
    for _ in 0..200 {
        first = outbox
            .after(outbox.cursor(RELAY).await.unwrap(), 500)
            .await
            .unwrap();
        if first.len() == 500 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (acked, failed) = js.publish(&first[..300]).await;
    assert_eq!((acked, failed), (300, None));
    // A run aborted while it works.
    let mut killed = bus.relay();
    let run = tokio::spawn(async move { killed.run_once().await });
    tokio::time::sleep(Duration::from_millis(5)).await;
    run.abort();
    let _ = run.await;

    // Only one relay runs at a time.
    let mut turn = db.pool.begin().await.unwrap();
    assert!(Outbox::take_turn(&mut turn, RELAY).await.unwrap());
    assert_eq!(bus.relay().run_once().await.unwrap(), 0, "the other waits");
    turn.rollback().await.unwrap();

    relay_all(&bus).await;
    let mut seen = Vec::new();
    for spec in &events::STREAMS {
        seen.extend(ids_in(&js, spec).await);
    }
    assert_eq!(seen.len(), written.len(), "each event once");
    let seen: HashSet<String> = seen.into_iter().collect();
    let want: HashSet<String> = written.iter().map(Uuid::to_string).collect();
    assert_eq!(seen, want, "nothing lost");
    // Each channel's events in order on its partition's stream.
    let messaging = ids_in(&js, &events::STREAMS[4]).await;
    let in_order: Vec<String> = written
        .iter()
        .map(Uuid::to_string)
        .filter(|id| messaging.contains(id))
        .collect();
    assert_eq!(in_order, messaging);
    // Pruned behind the only reader; nothing left behind it.
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM infra.outbox")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let lag = outbox.lag().await.unwrap();
    assert_eq!((lag[0].consumer.as_str(), lag[0].behind), (RELAY, 0));

    drop_streams(&js).await;
    db.finish().await;
}

/// A wake after a commit ends the relay's wait at once, long before its
/// poll (an hour here), and what was committed is relayed. Woken while
/// another relay holds the turn, it tries again shortly, not at the poll.
#[tokio::test]
async fn a_wake_relays_without_waiting_for_the_poll() {
    let Some(db) = Db::new().await else { return };
    let Some(js) = jetstream().await else {
        db.finish().await;
        return;
    };
    let wake = Wake::default();
    let bus = EventBus::new(db.pool.clone(), js.clone()).with_wake(wake.clone());
    let mut relay = bus.relay().polling_every(Duration::from_secs(3600));
    let waiting = tokio::spawn(async move {
        let pace = relay.step().await;
        (relay, pace)
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "nothing to relay: it waits");
    let written = write(&db.pool, 3).await;
    wake.committed();
    let (mut relay, pace) = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("woken, not left for the poll")
        .unwrap();
    assert_eq!(pace, Pace::Now);
    relay_all(&bus).await;
    let mut seen = HashSet::new();
    for spec in &events::STREAMS {
        seen.extend(ids_in(&js, spec).await);
    }
    let want: HashSet<String> = written.iter().map(Uuid::to_string).collect();
    assert_eq!(seen, want);

    // Another relay's turn: retried shortly.
    let mut turn = db.pool.begin().await.unwrap();
    assert!(Outbox::take_turn(&mut turn, RELAY).await.unwrap());
    match relay.step().await {
        Pace::After(d) => assert!(d < Duration::from_secs(1), "{d:?}"),
        Pace::Now => panic!("it had no turn to run"),
    }
    turn.rollback().await.unwrap();

    drop_streams(&js).await;
    db.finish().await;
}

/// A reader takes an event only once every transaction before it has
/// finished: one still open holds back what was committed after it, and
/// nothing is skipped when it commits.
#[tokio::test]
async fn events_wait_for_older_transactions_still_open() {
    let Some(db) = Db::new().await else { return };
    let outbox = Outbox::new(db.pool.clone());
    let (slow, quick) = (Uuid::now_v7(), Uuid::now_v7());
    let event = |e: Uuid| NewEvent {
        id: e,
        aggregate: e,
        aggregate_seq: None,
        subject: "evt.directory.test",
        payload: b"x",
    };
    let mut open = db.pool.begin().await.unwrap();
    Outbox::record_in(&mut open, &[event(slow)]).await.unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    Outbox::record_in(&mut tx, &[event(quick)]).await.unwrap();
    tx.commit().await.unwrap();
    let start = outbox.cursor("test").await.unwrap();
    assert!(
        outbox.after(start, 10).await.unwrap().is_empty(),
        "held back"
    );
    open.commit().await.unwrap();
    // (Other tests' open transactions may hold them back a little more.)
    let mut got = Vec::new();
    for _ in 0..200 {
        got = outbox
            .after(start, 10)
            .await
            .unwrap()
            .iter()
            .map(|e| e.id)
            .collect();
        if !got.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(got, [slow, quick], "both, nothing skipped");
    db.finish().await;
}

/// A transaction open in another database of the same Postgres server
/// (dev's is shared) holds nothing back, even the oldest; one open in
/// ours does, until it commits, even if it writes its event only after a
/// younger transaction committed its own: then both come, in order, and
/// nothing is skipped.
#[tokio::test]
async fn only_this_databases_open_transactions_hold_events_back() {
    let Some(db) = Db::new().await else { return };
    let outbox = Outbox::new(db.pool.clone());
    let event = |e: Uuid| NewEvent {
        id: e,
        aggregate: e,
        aggregate_seq: None,
        subject: "evt.directory.test",
        payload: b"x",
    };
    let txid_sql = "SELECT pg_current_xact_id()::text::int8";
    // The oldest: in another database, open throughout.
    let mut elsewhere = sqlx::postgres::PgConnection::connect_with(&db.admin)
        .await
        .unwrap();
    elsewhere.execute("BEGIN").await.unwrap();
    let other: i64 = sqlx::query_scalar(txid_sql)
        .fetch_one(&mut elsewhere)
        .await
        .unwrap();
    // Then ours, which has its id but writes later.
    let mut older = db.pool.begin().await.unwrap();
    let ours: i64 = sqlx::query_scalar(txid_sql)
        .fetch_one(&mut *older)
        .await
        .unwrap();
    assert!(other < ours);
    let (late, early) = (Uuid::now_v7(), Uuid::now_v7());
    let mut tx = db.pool.begin().await.unwrap();
    Outbox::record_in(&mut tx, &[event(early)]).await.unwrap();
    tx.commit().await.unwrap();
    let start = outbox.cursor("test").await.unwrap();
    assert!(
        outbox.after(start, 10).await.unwrap().is_empty(),
        "held back: the older one may still write"
    );
    Outbox::record_in(&mut older, &[event(late)]).await.unwrap();
    older.commit().await.unwrap();
    // The other database's transaction is still open: neither waits.
    let mut got = Vec::new();
    for _ in 0..200 {
        got = outbox
            .after(start, 10)
            .await
            .unwrap()
            .iter()
            .map(|e| e.id)
            .collect();
        if !got.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(got, [late, early], "both, in commit-visibility order");
    elsewhere.execute("ROLLBACK").await.unwrap();
    drop(elsewhere);
    db.finish().await;
}

/// A consumer that fails on events whose type says "poison".
struct Picky {
    handled: AtomicUsize,
    healed: std::sync::atomic::AtomicBool,
    ids: std::sync::Mutex<Vec<Uuid>>,
}

impl Handler for Picky {
    fn name(&self) -> &'static str {
        "picky"
    }
    fn stream(&self) -> &'static StreamSpec {
        &events::STREAMS[4]
    }
    fn subjects(&self) -> Vec<String> {
        vec!["evt.messaging.>".to_owned()]
    }
    async fn handle(&self, event: &Delivered) -> Result<(), Failure> {
        let e = EventEnvelope::decode(event.payload.as_ref())
            .map_err(|e| Failure::Failed(e.to_string()))?;
        if e.r#type == "poison" && !self.healed.load(Ordering::SeqCst) {
            return Err(Failure::Failed("can't read it".into()));
        }
        self.ids
            .lock()
            .unwrap()
            .push(Uuid::from_slice(&e.event_id).unwrap());
        self.handled.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Another consumer of the same stream, counting what it gets.
struct Bystander(AtomicUsize);

impl Handler for Bystander {
    fn name(&self) -> &'static str {
        "bystander"
    }
    fn stream(&self) -> &'static StreamSpec {
        &events::STREAMS[4]
    }
    fn subjects(&self) -> Vec<String> {
        Vec::new()
    }
    async fn handle(&self, _: &Delivered) -> Result<(), Failure> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// A consumer gets every event; one that keeps failing goes to the DLQ
/// after `MAX_DELIVER` tries without holding the others back; `dlq ls`
/// shows it and `replay` brings it back to that consumer alone, under
/// its original subject: another consumer of the stream doesn't get it
/// again.
#[tokio::test]
async fn a_poison_event_is_dead_lettered_and_replayed() {
    let Some(js) = jetstream().await else { return };
    js.ensure_streams().await.unwrap();
    let channel = Uuid::now_v7();
    let subject = events::messaging_subject(channel.as_bytes(), "message_created");
    let mut ids = Vec::new();
    for i in 0..5 {
        let id = Uuid::now_v7();
        let kind = if i == 2 { "poison" } else { "fine" };
        let mut headers = async_nats::HeaderMap::new();
        headers.insert(NATS_MESSAGE_ID, id.to_string());
        js.context()
            .publish_with_headers(
                js.namespace().subject(&subject),
                headers,
                envelope(id, kind).into(),
            )
            .await
            .unwrap()
            .await
            .unwrap();
        ids.push(id);
    }
    let picky = Arc::new(Picky {
        handled: AtomicUsize::new(0),
        healed: false.into(),
        ids: std::sync::Mutex::new(Vec::new()),
    });
    let mut consumer = Consumer::new(js.clone(), picky.clone()).with_delays(|_| Duration::ZERO);
    for _ in 0..50 {
        consumer.run_once().await.unwrap();
        if !cli::dead_letters(&js, Some("picky"), 10)
            .await
            .unwrap()
            .is_empty()
        {
            break;
        }
    }
    assert_eq!(picky.handled.load(Ordering::SeqCst), 4, "the rest went on");
    let bystander = Arc::new(Bystander(AtomicUsize::new(0)));
    let mut other = Consumer::new(js.clone(), bystander.clone());
    for _ in 0..10 {
        other.run_once().await.unwrap();
        if bystander.0.load(Ordering::SeqCst) == 5 {
            break;
        }
    }
    assert_eq!(bystander.0.load(Ordering::SeqCst), 5, "all, poison too");
    let letters = cli::dead_letters(&js, Some("picky"), 10).await.unwrap();
    assert_eq!(letters.len(), 1);
    assert_eq!(
        (
            letters[0].event,
            letters[0].subject.as_str(),
            letters[0].error.as_str()
        ),
        (Some(ids[2]), subject.as_str(), "can't read it")
    );

    picky.healed.store(true, Ordering::SeqCst);
    cli::replay(&js, &letters[0]).await.unwrap();
    for _ in 0..10 {
        consumer.run_once().await.unwrap();
        if picky.handled.load(Ordering::SeqCst) == 5 {
            break;
        }
    }
    let mut handled = picky.ids.lock().unwrap().clone();
    handled.sort();
    assert_eq!(handled, ids);
    assert!(cli::dead_letters(&js, None, 10).await.unwrap().is_empty());
    // The replay was picky's alone (one fetch waits a second for it).
    assert_eq!(other.run_once().await.unwrap(), 0);
    assert_eq!(bystander.0.load(Ordering::SeqCst), 5, "not again");
    let kept = js
        .stream(&events::STREAMS[4])
        .await
        .unwrap()
        .info()
        .await
        .unwrap()
        .config
        .subjects
        .clone();
    assert!(
        kept.iter().any(|s| s.ends_with("rpl.*.evt.messaging.>")),
        "the stream keeps replays: {kept:?}"
    );
    drop_streams(&js).await;
}

/// A `nats-server` of the test's own, on a free port, keeping its data in
/// `dir` (so a restart keeps the streams).
struct OwnNats {
    child: std::process::Child,
    port: u16,
    dir: std::path::PathBuf,
}

impl OwnNats {
    fn start(port: u16, dir: &std::path::Path) -> Option<Self> {
        let child = std::process::Command::new("nats-server")
            .args(["-js", "-a", "127.0.0.1", "-p", &port.to_string(), "-sd"])
            .arg(dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        Some(Self {
            child,
            port,
            dir: dir.to_owned(),
        })
    }

    fn stop(mut self) -> (u16, std::path::PathBuf) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        (self.port, self.dir.clone())
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn until_up(port: u16) -> Option<async_nats::Client> {
    for _ in 0..50 {
        if let Some(c) = nats_at(&format!("nats://127.0.0.1:{port}")).await {
            return Some(c);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

/// NATS restarted under a running relay and consumer: both carry on where
/// they stopped once it is back, and every event arrives once.
#[tokio::test]
async fn a_nats_restart_loses_nothing() {
    let Some(db) = Db::new().await else { return };
    let dir = std::env::temp_dir().join(format!("kizuna-nats-{}", Uuid::now_v7().simple()));
    let port = free_port();
    let Some(nats) = OwnNats::start(port, &dir) else {
        eprintln!("no nats-server on PATH: skipping");
        db.finish().await;
        return;
    };
    let Some(_probe) = until_up(port).await else {
        eprintln!("nats-server didn't start: skipping");
        nats.stop();
        db.finish().await;
        return;
    };
    let client = async_nats::ConnectOptions::new()
        .retry_on_initial_connect()
        .connect(format!("nats://127.0.0.1:{port}"))
        .await
        .unwrap();
    let js = JetStream::on(client, Namespace::default());
    let bus = EventBus::new(db.pool.clone(), js.clone());
    let mut written = write(&db.pool, 50).await;
    relay_all(&bus).await;

    // Down: the relay fails and keeps everything in the outbox.
    let (port, dir) = nats.stop();
    written.extend(write(&db.pool, 50).await);
    assert!(bus.relay().run_once().await.is_err());

    // Back: the relay and a consumer carry on.
    let nats = OwnNats::start(port, &dir).unwrap();
    until_up(port).await.unwrap();
    let mut relayed = false;
    for _ in 0..100 {
        if bus.relay().run_once().await.is_ok() {
            relayed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(relayed, "the relay resumed");
    relay_all(&bus).await;
    let picky = Arc::new(Picky {
        handled: AtomicUsize::new(0),
        healed: true.into(),
        ids: std::sync::Mutex::new(Vec::new()),
    });
    let mut consumer = Consumer::new(js.clone(), picky.clone());
    for _ in 0..20 {
        let _ = consumer.run_once().await;
        if picky.handled.load(Ordering::SeqCst) >= 90 {
            break;
        }
    }
    // The messaging events (9 in 10), each once.
    let got: HashSet<Uuid> = picky.ids.lock().unwrap().iter().copied().collect();
    assert_eq!(got.len(), picky.handled.load(Ordering::SeqCst));
    assert_eq!(got.len(), 90);
    assert!(got.iter().all(|id| written.contains(id)));
    nats.stop();
    let _ = std::fs::remove_dir_all(&dir);
    db.finish().await;
}
