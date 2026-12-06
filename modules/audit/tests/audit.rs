//! The audit log (slice 3.5) against a real PostgreSQL 18
//! (`KIZUNA_TEST_DATABASE_URL`; skipped without it).

mod common;

use common::TestDb;
use kizuna_module_audit::{
    ActorKind, Audit, Broken, Cursor, Error, NewEvent, Outcome, STREAMS, Source, maintain,
    stream_of,
};
use sqlx::PgPool;
use uuid::Uuid;

const SIGNED_IN: &str = "auth.signed_in";
const FAILED: &str = "auth.sign_in_failed";

/// An actor whose events go to `stream`.
fn actor_in(stream: i16) -> Uuid {
    loop {
        let a = Uuid::now_v7();
        if stream_of(Some(a)) == stream {
            return a;
        }
    }
}

async fn verify_all(audit: &Audit) -> Vec<Result<i64, Broken>> {
    let mut out = Vec::new();
    for s in 0..STREAMS {
        out.push(audit.verify(s).await.expect("read").map(|v| v.events));
    }
    out
}

/// Tampering needs the trigger off: only the database's owner can.
async fn tamper(pool: &PgPool, sql: &str, id: Uuid) {
    let mut tx = pool.begin().await.expect("begin");
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .expect("replica");
    sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
        .bind(id)
        .execute(&mut *tx)
        .await
        .expect("tamper");
    tx.commit().await.expect("commit");
}

/// Events chain per stream, in order even when written at once; each
/// stream verifies, and the ids and times come back. Bad input is refused.
#[tokio::test]
async fn events_chain_and_verify() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let audit = Audit::new(db.pool.clone());
    assert!(verify_all(&audit).await.iter().all(|v| *v == Ok(0)));

    // Twenty at once from one person: one chain, 1..=20.
    let ada = actor_in(5);
    let mut writes = Vec::new();
    for _ in 0..20 {
        let a = audit.clone();
        writes.push(tokio::spawn(async move {
            a.record_now(&NewEvent::own(ada, SIGNED_IN, r#"{"device": "Mac"}"#))
                .await
                .expect("recorded")
                .expect("written")
        }));
    }
    let mut seqs = Vec::new();
    for w in writes {
        let r = w.await.expect("joined");
        assert_eq!(r.stream, 5);
        assert!(r.occurred_at_ms > 0);
        seqs.push(r.chain_seq);
    }
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=20).collect::<Vec<_>>());

    // The system's and another person's, in a caller's transaction.
    let bo = actor_in(9);
    let mut tx = db.pool.begin().await.expect("begin");
    let system = NewEvent {
        actor: None,
        actor_kind: ActorKind::System,
        outcome: Outcome::Error,
        ..NewEvent::own(bo, "auth.session_ended", "{}")
    };
    assert_eq!(
        Audit::record(&mut tx, &system)
            .await
            .unwrap()
            .unwrap()
            .stream,
        0
    );
    let with_all = NewEvent {
        workspace: Some(Uuid::now_v7()),
        target: Some(("session", Uuid::now_v7())),
        ip: Some("203.0.113.7".parse().unwrap()),
        user_agent: Some("kizuna/0.1"),
        count: 3,
        occurred_at: Some("2026-12-01T10:00:00.123456Z"),
        ..NewEvent::own(bo, FAILED, r#"{"b": 1, "a": [2, "x"]}"#)
    };
    let r = Audit::record(&mut tx, &with_all).await.unwrap().unwrap();
    assert_eq!(r.occurred_at_ms, 1_796_119_200_123, "the given time");
    tx.commit().await.unwrap();

    let mut expect = vec![Ok(0); 16];
    expect[0] = Ok(1);
    expect[5] = Ok(20);
    expect[9] = Ok(1);
    assert_eq!(verify_all(&audit).await, expect);

    // Refused: no count, details that aren't an object, a bad time.
    for bad in [
        NewEvent {
            count: 0,
            ..NewEvent::own(ada, SIGNED_IN, "{}")
        },
        NewEvent::own(ada, SIGNED_IN, "[1]"),
    ] {
        assert!(matches!(
            audit.record_now(&bad).await,
            Err(Error::Invalid(_))
        ));
    }
    assert!(matches!(
        audit
            .record_now(&NewEvent::own(ada, SIGNED_IN, "{oops"))
            .await,
        Err(Error::Db(_))
    ));
    assert!(matches!(
        audit
            .record_now(&NewEvent {
                occurred_at: Some("yesterday-ish"),
                ..NewEvent::own(ada, SIGNED_IN, "{}")
            })
            .await,
        Err(Error::Db(_))
    ));
    assert_eq!(verify_all(&audit).await, expect, "nothing half-written");
    db.drop().await;
}

/// The identity server's events are written once, by their id there.
#[tokio::test]
async fn identity_server_events_are_written_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let audit = Audit::new(db.pool.clone());
    let ada = Uuid::now_v7();
    let event = NewEvent {
        source: Source::Idp,
        external_id: Some("zitadel:42"),
        outcome: Outcome::Denied,
        occurred_at: Some("2026-12-02T08:00:00Z"),
        ..NewEvent::own(ada, FAILED, "{}")
    };
    assert!(audit.record_now(&event).await.unwrap().is_some());
    assert_eq!(audit.record_now(&event).await.unwrap(), None);
    let other = NewEvent {
        external_id: Some("zitadel:43"),
        ..event.clone()
    };
    assert!(audit.record_now(&other).await.unwrap().is_some());

    // The cursor: none, then moved, then moved again.
    let start = audit.idp_cursor("https://id.example", 90).await.unwrap();
    assert!(start.len() == 20 && start.ends_with('Z'), "{start}");
    for at in ["2026-12-02T08:00:00Z", "2026-12-02T09:00:00Z"] {
        let mut tx = db.pool.begin().await.unwrap();
        Audit::set_idp_cursor(&mut tx, "https://id.example", at)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            audit.idp_cursor("https://id.example", 90).await.unwrap(),
            at
        );
    }
    db.drop().await;
}

/// Rows can't be changed or removed; when someone with the keys does it
/// anyway, verifying finds where.
#[tokio::test]
async fn tampering_breaks_the_chain() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let audit = Audit::new(db.pool.clone());
    let ada = actor_in(2);
    let mut ids = Vec::new();
    for i in 0..5 {
        let details = format!(r#"{{"n": {i}}}"#);
        ids.push(
            audit
                .record_now(&NewEvent::own(ada, SIGNED_IN, &details))
                .await
                .unwrap()
                .unwrap()
                .id,
        );
    }
    for sql in [
        "UPDATE audit.events SET count = 2 WHERE id = $1",
        "DELETE FROM audit.events WHERE id = $1",
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(ids[1])
            .execute(&db.pool)
            .await
            .unwrap_err();
        assert!(refused.to_string().contains("append-only"), "{refused}");
    }
    assert_eq!(audit.verify(2).await.unwrap().map(|v| v.events), Ok(5));

    // Not hashed: the IP address may be scrubbed.
    tamper(
        &db.pool,
        "UPDATE audit.events SET ip = '198.51.100.1' WHERE id = $1",
        ids[0],
    )
    .await;
    assert!(audit.verify(2).await.unwrap().is_ok());

    tamper(
        &db.pool,
        r#"UPDATE audit.events SET details = '{"n": 9}' WHERE id = $1"#,
        ids[3],
    )
    .await;
    let broken = audit.verify(2).await.unwrap().unwrap_err();
    assert_eq!(
        (broken.chain_seq, broken.why),
        (4, "it was changed after it was written")
    );

    let ben = actor_in(7);
    for _ in 0..3 {
        audit
            .record_now(&NewEvent::own(ben, SIGNED_IN, "{}"))
            .await
            .unwrap();
    }
    let middle: Uuid =
        sqlx::query_scalar("SELECT id FROM audit.events WHERE stream = 7 AND chain_seq = 2")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    tamper(&db.pool, "DELETE FROM audit.events WHERE id = $1", middle).await;
    assert_eq!(audit.verify(7).await.unwrap().unwrap_err().chain_seq, 2);

    let cy = actor_in(11);
    for _ in 0..2 {
        audit
            .record_now(&NewEvent::own(cy, SIGNED_IN, "{}"))
            .await
            .unwrap();
    }
    let last: Uuid =
        sqlx::query_scalar("SELECT id FROM audit.events WHERE stream = 11 AND chain_seq = 2")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    tamper(&db.pool, "DELETE FROM audit.events WHERE id = $1", last).await;
    assert_eq!(
        audit.verify(11).await.unwrap().unwrap_err(),
        Broken {
            stream: 11,
            chain_seq: 0,
            why: "the chain's head doesn't match its last event"
        },
        "the last one removed: the head says so"
    );
    db.drop().await;
}

/// A person reads their own events among the kinds asked, newest first,
/// from the last 90 days, a page at a time, with how many in all.
#[tokio::test]
async fn people_read_their_own_events() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let audit = Audit::new(db.pool.clone());
    let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
    for (who, action, at) in [
        (ada, SIGNED_IN, "2026-11-01T00:00:00Z"),
        (ada, FAILED, "2026-11-02T00:00:00Z"),
        (ada, SIGNED_IN, "2026-11-03T00:00:00Z"),
        (ada, "auth.password_changed", "2026-11-04T00:00:00Z"),
        (bo, SIGNED_IN, "2026-11-05T00:00:00Z"),
        (ada, SIGNED_IN, "2020-01-01T00:00:00Z"),
    ] {
        audit
            .record_now(&NewEvent {
                occurred_at: Some(at),
                ..NewEvent::own(who, action, r#"{"z": 1, "a": "x"}"#)
            })
            .await
            .unwrap();
    }
    let kinds = [SIGNED_IN, FAILED];
    let (page, total) = audit
        .own_events(ada, &kinds, 90, None, 2, 100)
        .await
        .unwrap();
    assert_eq!(total, 3, "not bo's, not the password, not the old one");
    let actions: Vec<&str> = page.iter().map(|r| r.action.as_str()).collect();
    assert_eq!(actions, [SIGNED_IN, FAILED]);
    assert_eq!(
        page[0].details, r#"{"a": "x", "z": 1}"#,
        "as Postgres keeps it"
    );
    assert_eq!(
        (page[0].source.as_str(), page[0].count, page[0].target),
        ("kizuna", 1, None)
    );
    assert!(page[0].occurred_at_ms > page[1].occurred_at_ms);
    let last = page.last().unwrap();
    let (rest, _) = audit
        .own_events(
            ada,
            &kinds,
            90,
            Some(Cursor {
                occurred_at_ms: last.occurred_at_ms,
                id: last.id,
            }),
            2,
            100,
        )
        .await
        .unwrap();
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].occurred_at_ms, 1_793_491_200_000);
    // Within one millisecond: paged one at a time, none skipped or repeated.
    let cy = Uuid::now_v7();
    for at in [
        "2026-11-10T00:00:00.123900Z",
        "2026-11-10T00:00:00.123100Z",
        "2026-11-10T00:00:00.123500Z",
    ] {
        audit
            .record_now(&NewEvent {
                occurred_at: Some(at),
                ..NewEvent::own(cy, SIGNED_IN, "{}")
            })
            .await
            .unwrap();
    }
    let (mut seen, mut before) = (Vec::new(), None);
    loop {
        let (page, _) = audit
            .own_events(cy, &kinds, 90, before, 1, 100)
            .await
            .unwrap();
        let Some(r) = page.first() else { break };
        seen.push(r.id);
        before = Some(Cursor {
            occurred_at_ms: r.occurred_at_ms,
            id: r.id,
        });
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 3);
    let (_, capped) = audit.own_events(ada, &kinds, 90, None, 1, 2).await.unwrap();
    assert_eq!(capped, 2, "counted up to the cap");
    let (none, zero) = audit.own_events(ada, &[], 90, None, 10, 100).await.unwrap();
    assert!(none.is_empty() && zero == 0);
    db.drop().await;
}

/// Partitions: made once, a month ahead; anything outside lands in the
/// default one, which upkeep counts.
#[tokio::test]
async fn partitions_are_kept_up() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let first = maintain(&db.pool).await.unwrap();
    assert_eq!((first.made, first.in_default), (0, 0), "made when migrated");
    Audit::new(db.pool.clone())
        .record_now(&NewEvent {
            occurred_at: Some("2001-01-01T00:00:00Z"),
            ..NewEvent::own(Uuid::now_v7(), SIGNED_IN, "{}")
        })
        .await
        .unwrap();
    assert_eq!(maintain(&db.pool).await.unwrap().in_default, 1);
    db.drop().await;
}
