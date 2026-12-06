//! Messaging against a real PostgreSQL (18+). Each test makes its own
//! database from `KIZUNA_TEST_DATABASE_URL`; without it they pass without
//! running (CI has one).
#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use kizuna_module_messaging::{
    Anchor, BODY_FORMAT_PROTO, Kind, Mentions, Messaging, NewMessage, PAGE_MAX, Page, migrate,
    pending_migrations,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Executor as _, PgPool};
use uuid::Uuid;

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
            .max_connections(20)
            .connect_with(admin.clone().database(&name))
            .await
            .expect("connect to the test database");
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
}

fn message(channel: Uuid, workspace: Uuid, body: &[u8]) -> (Uuid, Vec<u8>, Uuid, Uuid) {
    (Uuid::now_v7(), body.to_vec(), channel, workspace)
}

/// Posts one message in a transaction of its own; its seq.
async fn post(pool: &PgPool, channel: Uuid, workspace: Uuid, body: &[u8]) -> (Uuid, i64) {
    let (id, body, channel, workspace) = message(channel, workspace, body);
    let mut tx = pool.begin().await.unwrap();
    let head = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace: Some(workspace),
            id,
            author: Uuid::now_v7(),
            kind: Kind::Default,
            reply_to: None,
            mentions: Mentions::default(),
            key_id: Uuid::now_v7(),
            body_ct: &body,
            body_nonce: &[0; 12],
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    (id, head.head.last_seq)
}

#[tokio::test]
async fn migrations_apply_once_and_make_sixteen_partitions() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    assert!(!pending_migrations(&db.pool).await.unwrap().is_empty());
    migrate(&db.pool).await.unwrap();
    migrate(&db.pool).await.expect("safe to run again");
    assert!(pending_migrations(&db.pool).await.unwrap().is_empty());
    let parts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_inherits WHERE inhparent = 'messaging.messages'::regclass",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(parts, 16);
    db.drop().await;
}

/// The first message makes the head; 50 posts at once to one channel get
/// seqs 1..=50, no gaps or repeats, in commit order; another channel
/// counts on its own.
#[tokio::test]
async fn concurrent_posts_to_one_channel_get_dense_ordered_seqs() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, other, ws) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let m = Messaging::new(db.pool.clone());
    assert_eq!(m.head(channel).await.unwrap(), None);

    let posts: Vec<_> = (0..50)
        .map(|i| {
            let pool = db.pool.clone();
            tokio::spawn(async move { post(&pool, channel, ws, format!("m{i}").as_bytes()).await })
        })
        .collect();
    let mut seqs = Vec::new();
    for p in posts {
        seqs.push(p.await.unwrap().1);
    }
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=50).collect::<Vec<_>>());
    let (_, first_elsewhere) = post(&db.pool, other, ws, b"x").await;
    assert_eq!(first_elsewhere, 1);

    let head = m.head(channel).await.unwrap().unwrap();
    assert_eq!(
        (
            head.last_seq,
            head.last_message_seq,
            head.message_count,
            head.workspace_id
        ),
        (50, 50, 50, Some(ws))
    );
    let stored = m
        .page(channel, Anchor::After(0), 100)
        .await
        .unwrap()
        .unwrap()
        .messages;
    assert_eq!(stored.len(), 50);
    assert!(stored.windows(2).all(|w| w[0].seq + 1 == w[1].seq));
    assert_eq!(head.last_message_id, Some(stored[49].id));
    assert!(
        stored
            .iter()
            .all(|s| s.body_format == BODY_FORMAT_PROTO && s.kind == Kind::Default)
    );
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    assert!(
        (now_ms - stored[0].created_at_ms).abs() < 60_000,
        "from the UUIDv7"
    );
    db.drop().await;
}

/// The seqs of a page, and its flags.
fn shape(p: &Page) -> (Vec<i64>, bool, bool, i64) {
    (
        p.messages.iter().map(|m| m.seq).collect(),
        p.more_before,
        p.more_after,
        p.last_seq,
    )
}

fn seqs(r: std::ops::RangeInclusive<i64>) -> Vec<i64> {
    r.collect()
}

/// Every anchor and edge: an empty channel, exactly one page, one more
/// than a page, around both ends and the middle, anchors past either end,
/// an id; the flags say what lies beyond.
#[tokio::test]
async fn pages_cover_every_anchor_and_edge() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let m = Messaging::new(db.pool.clone());
    let ws = Uuid::now_v7();
    let page = |channel: Uuid, anchor: Anchor, n: usize| {
        let m = m.clone();
        async move { m.page(channel, anchor, n).await.unwrap().unwrap() }
    };

    // Empty: nothing either side, from any anchor.
    let empty = Uuid::now_v7();
    for anchor in [
        Anchor::Latest,
        Anchor::Before(5),
        Anchor::After(0),
        Anchor::Around(3),
    ] {
        assert_eq!(
            shape(&page(empty, anchor, 10).await),
            (vec![], false, false, 0)
        );
    }
    assert_eq!(
        m.page(empty, Anchor::AroundId(Uuid::now_v7()), 10)
            .await
            .unwrap(),
        None
    );

    // Exactly one page (10), then one more than a page (11).
    let ten = Uuid::now_v7();
    for i in 0..10 {
        post(&db.pool, ten, ws, format!("{i}").as_bytes()).await;
    }
    assert_eq!(
        shape(&page(ten, Anchor::Latest, 10).await),
        (seqs(1..=10), false, false, 10)
    );
    assert_eq!(
        shape(&page(ten, Anchor::After(0), 10).await),
        (seqs(1..=10), false, false, 10)
    );
    assert_eq!(
        shape(&page(ten, Anchor::Before(11), 10).await),
        (seqs(1..=10), false, false, 10)
    );
    post(&db.pool, ten, ws, b"10").await;
    assert_eq!(
        shape(&page(ten, Anchor::Latest, 10).await),
        (seqs(2..=11), true, false, 11)
    );
    assert_eq!(
        shape(&page(ten, Anchor::After(0), 10).await),
        (seqs(1..=10), false, true, 11)
    );
    assert_eq!(
        shape(&page(ten, Anchor::Before(11), 10).await),
        (seqs(1..=10), false, true, 11)
    );

    // A longer channel: 100.
    let ch = Uuid::now_v7();
    let mut ids = Vec::new();
    for i in 0..100 {
        ids.push(post(&db.pool, ch, ws, format!("{i}").as_bytes()).await.0);
    }
    assert_eq!(
        shape(&page(ch, Anchor::Latest, 20).await),
        (seqs(81..=100), true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Before(81), 20).await),
        (seqs(61..=80), true, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Before(15), 20).await),
        (seqs(1..=14), false, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::After(20), 20).await),
        (seqs(21..=40), true, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::After(90), 20).await),
        (seqs(91..=100), true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::After(100), 20).await),
        (vec![], true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Before(1), 20).await),
        (vec![], false, true, 100)
    );
    // Past either end: clamped.
    assert_eq!(
        shape(&page(ch, Anchor::Before(i64::MAX), 5).await),
        (seqs(96..=100), true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::After(-3), 5).await),
        (seqs(1..=5), false, true, 100)
    );
    // Around: half before, the anchor and the rest after; an end gives its
    // room to the other side.
    assert_eq!(
        shape(&page(ch, Anchor::Around(50), 10).await),
        (seqs(45..=54), true, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Around(2), 10).await),
        (seqs(1..=10), false, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Around(1), 10).await),
        (seqs(1..=10), false, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Around(100), 10).await),
        (seqs(91..=100), true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Around(99), 10).await),
        (seqs(91..=100), true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Around(500), 10).await),
        (seqs(91..=100), true, false, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::Around(50), 1).await),
        (vec![50], true, true, 100)
    );
    assert_eq!(
        shape(&page(ch, Anchor::AroundId(ids[49]), 10).await),
        (seqs(45..=54), true, true, 100),
        "the 50th message"
    );
    assert_eq!(
        m.page(ch, Anchor::AroundId(ids[0]), 10)
            .await
            .unwrap()
            .map(|p| p.messages.len()),
        Some(10)
    );
    assert_eq!(
        m.page(ten, Anchor::AroundId(ids[0]), 10).await.unwrap(),
        None,
        "another channel's message"
    );
    // Limits are clamped, not refused.
    assert_eq!(page(ch, Anchor::Latest, 0).await.messages.len(), 1);
    assert_eq!(
        page(ch, Anchor::After(0), usize::MAX).await.messages.len(),
        100
    );
    // Room for the app's page (HISTORY_PAGE_MAX, 120).
    const { assert!(PAGE_MAX >= 120) };
    db.drop().await;
}

/// A post that rolls back leaves no gap: the head moved with it.
#[tokio::test]
async fn a_rolled_back_post_leaves_no_gap() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    post(&db.pool, channel, ws, b"one").await;
    let mut tx = db.pool.begin().await.unwrap();
    let head = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace: Some(ws),
            id: Uuid::now_v7(),
            author: Uuid::now_v7(),
            kind: Kind::System,
            reply_to: None,
            mentions: Mentions::default(),
            key_id: Uuid::now_v7(),
            body_ct: b"lost",
            body_nonce: &[0; 12],
        },
    )
    .await
    .unwrap();
    assert_eq!(head.head.last_seq, 2);
    tx.rollback().await.unwrap();
    let (_, seq) = post(&db.pool, channel, ws, b"two").await;
    assert_eq!(seq, 2);
    // A nonce must be 12 bytes.
    let mut tx = db.pool.begin().await.unwrap();
    let bad = Messaging::post(
        &mut tx,
        &NewMessage {
            channel,
            workspace: Some(ws),
            id: Uuid::now_v7(),
            author: Uuid::now_v7(),
            kind: Kind::Default,
            reply_to: None,
            mentions: Mentions::default(),
            key_id: Uuid::now_v7(),
            body_ct: b"x",
            body_nonce: &[0; 8],
        },
    )
    .await;
    assert!(bad.is_err());
    // The pool closes only once every connection is back.
    drop(tx);
    db.drop().await;
}

/// Slice 2.4's event log: each post writes its event (seq, kind, message
/// id; no payload), the partitions for today and the week ahead exist
/// after migrating, and maintaining again is idempotent with nothing in
/// the DEFAULT partition.
#[tokio::test]
async fn every_post_is_logged_and_the_log_is_kept_in_daily_partitions() {
    use kizuna_module_messaging::events::{self, AHEAD_DAYS, EventKind, KEEP_DAYS};
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let parts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_inherits WHERE inhparent = 'messaging.channel_events'::regclass",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(parts, 8 + 1, "today, 7 days ahead, and the default");
    let again = events::maintain(&db.pool, KEEP_DAYS, AHEAD_DAYS)
        .await
        .unwrap();
    assert_eq!((again.made, again.dropped, again.in_default), (0, 0, 0));
    assert!(
        events::maintain(&db.pool, 0, AHEAD_DAYS).await.is_err(),
        "days out of range"
    );

    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (first, _) = post(&db.pool, channel, ws, b"one").await;
    let (second, _) = post(&db.pool, channel, ws, b"two").await;
    let logged: Vec<(i64, i16, Option<Uuid>, Vec<u8>)> = sqlx::query_as(
        "SELECT seq, kind, message_id, payload FROM messaging.channel_events
         WHERE channel_id = $1 ORDER BY seq",
    )
    .bind(channel)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let created = EventKind::Created.as_db();
    assert_eq!(
        logged,
        vec![
            (1, created, Some(first), Vec::new()),
            (2, created, Some(second), Vec::new())
        ]
    );
    let in_default: i64 =
        sqlx::query_scalar("SELECT count(*) FROM messaging.channel_events_default")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(in_default, 0);
    db.drop().await;
}

/// Slice 2.4's resync read: only channels past their cursor come back, in
/// the order asked; an open one with what changed since (dense, to the
/// head), a closed one with its head only; a gap the log can't cover (its
/// start dropped, or longer than a page) is a reload.
#[tokio::test]
async fn deltas_cover_only_what_changed_or_say_reload() {
    use kizuna_module_messaging::{Cursor, Since};
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let ws = Uuid::now_v7();
    let (quiet, busy, closed, pruned, never) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    post(&db.pool, quiet, ws, b"q1").await;
    for i in 1..=5 {
        post(&db.pool, busy, ws, format!("b{i}").as_bytes()).await;
        post(&db.pool, closed, ws, b"c").await;
        post(&db.pool, pruned, ws, b"p").await;
    }
    // The log of `pruned` lost its oldest rows (a dropped partition).
    sqlx::query("DELETE FROM messaging.channel_events WHERE channel_id = $1 AND seq <= 3")
        .bind(pruned)
        .execute(&db.pool)
        .await
        .unwrap();
    let m = Messaging::new(db.pool.clone());
    let cursor = |channel, after, open| Cursor {
        channel,
        after,
        open,
    };
    let asked = [
        cursor(busy, 2, true),
        cursor(quiet, 1, true),
        cursor(closed, 0, false),
        cursor(pruned, 2, true),
        cursor(never, 0, true),
    ];
    let deltas = m.deltas(&asked, 10).await.unwrap();
    let got: Vec<(Uuid, i64)> = deltas
        .iter()
        .map(|d| (d.head.channel_id, d.head.last_seq))
        .collect();
    assert_eq!(
        got,
        vec![(busy, 5), (closed, 5), (pruned, 5)],
        "changed only, in order"
    );
    let Some(Since::Messages(busy_since)) = &deltas[0].since else {
        panic!("busy's messages: {:?}", deltas[0].since)
    };
    let seqs: Vec<i64> = busy_since.iter().map(|m| m.seq).collect();
    assert_eq!(seqs, vec![3, 4, 5]);
    assert_eq!(busy_since[0].body_ct, b"b3");
    assert_eq!(deltas[1].since, None, "closed: the head only");
    assert_eq!(
        deltas[2].since,
        Some(Since::Reload),
        "the log starts past the cursor"
    );
    // Past the log's reach is fine once the cursor is inside it.
    let inside = m.deltas(&[cursor(pruned, 3, true)], 10).await.unwrap();
    assert!(matches!(&inside[0].since, Some(Since::Messages(v)) if v.len() == 2));
    // Longer than a page: reload.
    let long = m.deltas(&[cursor(busy, 0, true)], 4).await.unwrap();
    assert_eq!(long[0].since, Some(Since::Reload));
    let fits = m.deltas(&[cursor(busy, 0, true)], 5).await.unwrap();
    assert!(matches!(&fits[0].since, Some(Since::Messages(v)) if v.len() == 5));
    assert!(m.deltas(&[], 10).await.unwrap().is_empty());
    db.drop().await;
}

/// A reply (7.2) is written only to a message of its own channel, read in
/// the same statement and returned with the head; a reply to a message
/// elsewhere, or to none, writes nothing (the head doesn't move). Pages,
/// deltas and `quoted` carry `reply_to`.
#[tokio::test]
async fn a_reply_is_written_only_to_a_message_of_its_channel() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, other, ws) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (original, _) = post(&db.pool, channel, ws, b"original").await;
    let (elsewhere, _) = post(&db.pool, other, ws, b"elsewhere").await;
    let reply = |to: Option<Uuid>, id: Uuid| NewMessage {
        channel,
        workspace: Some(ws),
        id,
        author: Uuid::now_v7(),
        kind: Kind::Reply,
        reply_to: to,
        mentions: Mentions::default(),
        key_id: Uuid::now_v7(),
        body_ct: b"reply",
        body_nonce: &[0; 12],
    };

    let id = Uuid::now_v7();
    let mut tx = db.pool.begin().await.unwrap();
    let posted = Messaging::post(&mut tx, &reply(Some(original), id))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(posted.head.last_seq, 2);
    let quoted = posted.quoted.expect("the original, with the head");
    assert_eq!(
        (
            quoted.id,
            quoted.seq,
            quoted.kind,
            quoted.body_ct.as_slice()
        ),
        (original, 1, Kind::Default, &b"original"[..])
    );

    for missing in [elsewhere, Uuid::now_v7()] {
        let mut tx = db.pool.begin().await.unwrap();
        let refused = Messaging::post(&mut tx, &reply(Some(missing), Uuid::now_v7())).await;
        assert_eq!(refused, Err(kizuna_module_messaging::Error::NoSuchReply));
        tx.rollback().await.unwrap();
    }
    let m = Messaging::new(db.pool.clone());
    assert_eq!(
        m.head(channel).await.unwrap().unwrap().last_seq,
        2,
        "nothing written"
    );

    let page = m.page(channel, Anchor::Latest, 10).await.unwrap().unwrap();
    let read: Vec<(i64, Kind, Option<Uuid>)> = page
        .messages
        .iter()
        .map(|s| (s.seq, s.kind, s.reply_to))
        .collect();
    assert_eq!(
        read,
        [(1, Kind::Default, None), (2, Kind::Reply, Some(original))]
    );
    let deltas = m
        .deltas(
            &[kizuna_module_messaging::Cursor {
                channel,
                after: 1,
                open: true,
            }],
            10,
        )
        .await
        .unwrap();
    let Some(kizuna_module_messaging::Since::Messages(since)) = &deltas[0].since else {
        panic!("messages since 1")
    };
    assert_eq!(since[0].reply_to, Some(original));

    // By (channel, id): only what is there, and only in its own channel.
    let mut found = m
        .quoted(&[
            (channel, original),
            (channel, elsewhere),
            (other, elsewhere),
            (channel, id),
        ])
        .await
        .unwrap();
    found.sort_by_key(|s| s.seq);
    let found: Vec<(Uuid, Uuid)> = found.iter().map(|s| (s.channel_id, s.id)).collect();
    assert_eq!(found.len(), 3);
    for pair in [(channel, original), (other, elsewhere), (channel, id)] {
        assert!(found.contains(&pair), "{pair:?}");
    }
    assert!(m.quoted(&[]).await.unwrap().is_empty());
    db.drop().await;
}

/// Mentions (7.4) are stored as given and read back by pages, deltas and
/// `quoted`, and a reply's original comes back with its own. Only
/// `@channel` and roles move `last_broad_mention_seq` (counted on read);
/// people and `@here` don't. A partial index serves the broad ones.
#[tokio::test]
async fn mentions_are_kept_and_only_broad_ones_move_the_head() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    migrate(&db.pool).await.unwrap();
    let (channel, ws) = (Uuid::now_v7(), Uuid::now_v7());
    let (person, role) = (Uuid::now_v7(), Uuid::now_v7());
    let write = |mentions: Mentions, reply_to: Option<Uuid>| {
        let pool = db.pool.clone();
        async move {
            let id = Uuid::now_v7();
            let mut tx = pool.begin().await.unwrap();
            let posted = Messaging::post(
                &mut tx,
                &NewMessage {
                    channel,
                    workspace: Some(ws),
                    id,
                    author: Uuid::now_v7(),
                    kind: if reply_to.is_some() {
                        Kind::Reply
                    } else {
                        Kind::Default
                    },
                    reply_to,
                    mentions,
                    key_id: Uuid::now_v7(),
                    body_ct: b"sealed",
                    body_nonce: &[0; 12],
                },
            )
            .await
            .unwrap();
            tx.commit().await.unwrap();
            (id, posted)
        }
    };
    let m = Messaging::new(db.pool.clone());
    let broad = || async { m.last_broad_mention(channel).await.unwrap() };
    assert_eq!(broad().await, None, "no head yet");

    let people = Mentions {
        users: vec![person],
        here: true,
        ..Mentions::default()
    };
    let (first, _) = write(people.clone(), None).await;
    assert_eq!(broad().await, Some(0), "people and @here aren't broad");
    let roles = Mentions {
        roles: vec![role],
        ..Mentions::default()
    };
    write(roles.clone(), None).await;
    assert_eq!(broad().await, Some(2));
    write(Mentions::default(), None).await;
    assert_eq!(broad().await, Some(2), "a plain message leaves it");
    let everyone = Mentions {
        everyone: true,
        ..Mentions::default()
    };
    let (_, reply) = write(everyone.clone(), Some(first)).await;
    assert_eq!(broad().await, Some(4));
    assert_eq!(
        reply.quoted.unwrap().mentions,
        people,
        "the original with its own"
    );

    let page = m.page(channel, Anchor::Latest, 10).await.unwrap().unwrap();
    let read: Vec<Mentions> = page.messages.iter().map(|s| s.mentions.clone()).collect();
    assert_eq!(
        read,
        [people.clone(), roles, Mentions::default(), everyone.clone()]
    );
    let deltas = m
        .deltas(
            &[kizuna_module_messaging::Cursor {
                channel,
                after: 3,
                open: true,
            }],
            10,
        )
        .await
        .unwrap();
    let Some(kizuna_module_messaging::Since::Messages(since)) = &deltas[0].since else {
        panic!("messages since 3")
    };
    assert_eq!(since[0].mentions, everyone);
    let quoted = m.quoted(&[(channel, first)]).await.unwrap();
    assert_eq!(quoted[0].mentions, people);

    // Counting on read (8.3) uses the partial index, on a channel of
    // mostly plain messages, when the query repeats the index's predicate
    // (`&&` alone doesn't imply `cardinality(…) > 0` to the planner).
    sqlx::query(
        "INSERT INTO messaging.messages (channel_id, id, seq, author_id, key_id, body_ct, body_nonce)
         SELECT $1, uuidv7(), g, uuidv7(), uuidv7(), '\\x00', '\\x000000000000000000000000'
         FROM generate_series(100, 5099) g",
    )
    .bind(channel)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("ANALYZE messaging.messages")
        .execute(&db.pool)
        .await
        .unwrap();
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT count(*) FROM messaging.messages
         WHERE channel_id = $1 AND seq > $2
           AND (mention_everyone OR cardinality(mention_role_ids) > 0)
           AND (mention_everyone OR mention_role_ids && $3::uuid[])",
    )
    .bind(channel)
    .bind(0_i64)
    .bind(vec![role])
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let plan = plan.join("\n");
    // Each partition's copy of messages_broad_mentions is named
    // messages_pNN_channel_id_seq_idx (the primary key's is _pkey).
    assert!(
        plan.contains("_channel_id_seq_idx") && !plan.contains("Seq Scan"),
        "{plan}"
    );
    db.drop().await;
}
