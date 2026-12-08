//! The one transactional outbox (slice 2.5; docs/03 §5.12, ADRs 032, 033):
//! events written in the transaction of the change they tell of, read by
//! each consumer after its own cursor.
//!
//! - **Written** with [`Outbox::record_in`], in the caller's transaction:
//!   the event and its change commit together or not at all.
//! - **Read by commit visibility** ([`Outbox::after`]): a reader takes only
//!   rows whose transaction is below the oldest one still running *that
//!   could write this outbox*, so no row can appear behind a cursor later.
//!   A long transaction in this database delays delivery; nothing is
//!   skipped. One in another database of the same Postgres server holds
//!   nothing back (follow-up of 2.5): see [`Outbox::after`] for why that
//!   is safe.
//! - **One reader at a time** per consumer: [`Outbox::take_turn`] holds a
//!   transaction-level advisory lock for the run (released however it
//!   ends), as the authz relay does.
//! - **Pruned** behind the slowest cursor ([`Outbox::prune`]).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::Error;

/// An event to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewEvent<'a> {
    /// Its id (UUIDv7, the writer's): the envelope's `event_id` and
    /// JetStream's `Nats-Msg-Id`.
    pub id: Uuid,
    pub aggregate: Uuid,
    /// The aggregate's own order (a channel's seq), if it has one.
    pub aggregate_seq: Option<i64>,
    /// `evt.{context}.…`.
    pub subject: &'a str,
    /// The encoded `EventEnvelope`.
    pub payload: &'a [u8],
}

/// An event as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub id: Uuid,
    /// The writing transaction's id (as `xid8`, which fits an `i64`).
    pub txid: i64,
    pub aggregate: Uuid,
    pub aggregate_seq: Option<i64>,
    pub subject: String,
    pub payload: Vec<u8>,
    pub created_at_ms: i64,
}

impl Stored {
    /// The position just after this event.
    #[must_use]
    pub fn position(&self) -> Cursor {
        Cursor {
            txid: self.txid,
            id: self.id,
        }
    }
}

/// A reader's position: the last event it handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Cursor {
    pub txid: i64,
    pub id: Uuid,
}

/// How far one reader is behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lag {
    pub consumer: String,
    /// Events after its cursor (counted up to [`LAG_COUNT_MAX`]).
    pub behind: i64,
    /// How long ago the oldest of them was written; `None`: none.
    pub oldest_age_ms: Option<i64>,
}

/// Lag counts stop here (an index range, not a whole-table count).
pub const LAG_COUNT_MAX: i64 = 100_000;

/// `pg_try_advisory_xact_lock` keys are this plus a hash of the consumer.
const LOCK_BASE: i64 = 0x6b69_7a75_6e61_0100;

/// The outbox, on a pool.
#[derive(Clone)]
pub struct Outbox {
    pool: PgPool,
}

impl Outbox {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Writes `events` in the caller's transaction (`conn`), in one
    /// statement.
    ///
    /// # Errors
    /// The database failed (the caller's transaction fails with it).
    pub async fn record_in(conn: &mut PgConnection, events: &[NewEvent<'_>]) -> Result<(), Error> {
        if events.is_empty() {
            return Ok(());
        }
        let ids: Vec<Uuid> = events.iter().map(|e| e.id).collect();
        let aggregates: Vec<Uuid> = events.iter().map(|e| e.aggregate).collect();
        let seqs: Vec<Option<i64>> = events.iter().map(|e| e.aggregate_seq).collect();
        let subjects: Vec<String> = events.iter().map(|e| e.subject.to_owned()).collect();
        let payloads: Vec<Vec<u8>> = events.iter().map(|e| e.payload.to_vec()).collect();
        sqlx::query!(
            "INSERT INTO infra.outbox (id, aggregate_id, aggregate_seq, subject, payload)
             SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::int8[], $4::text[], $5::bytea[])",
            &ids,
            &aggregates,
            &seqs as &[Option<i64>],
            &subjects,
            &payloads
        )
        .execute(conn)
        .await?;
        Ok(())
    }

    /// In `turn` (a transaction held for the run): whether this run is
    /// `consumer`'s only reader; `false` while another holds it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn take_turn(turn: &mut PgConnection, consumer: &str) -> Result<bool, Error> {
        let key = LOCK_BASE ^ i64::from(fnv(consumer));
        Ok(
            sqlx::query_scalar!(r#"SELECT pg_try_advisory_xact_lock($1) AS "mine!""#, key)
                .fetch_one(turn)
                .await?,
        )
    }

    /// `consumer`'s cursor (the start, for a new one).
    ///
    /// # Errors
    /// The database failed.
    pub async fn cursor(&self, consumer: &str) -> Result<Cursor, Error> {
        let row = sqlx::query!(
            r#"SELECT txid::text::int8 AS "txid!", event_id FROM infra.consumer_cursors
               WHERE consumer = $1"#,
            consumer
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map_or_else(Cursor::default, |r| Cursor {
            txid: r.txid,
            id: r.event_id,
        }))
    }

    /// Up to `limit` events after `cursor` that no transaction still
    /// running can be followed by, in (txid, id) order.
    ///
    /// **The horizon.** Rows are read below the lowest transaction id in
    /// the statement's own snapshot that is still running and *not known
    /// to be another database's* (or below the snapshot's `xmax` when there
    /// is none). Known means positively: a `pg_stat_activity` row with that
    /// exact `backend_xid` and a `datid` other than ours, or a
    /// `pg_prepared_xacts` row with that `transaction` and another
    /// database. Anything else (a backend still starting, a prepared
    /// transaction or a backend we can't see) counts as ours.
    ///
    /// Why nothing is skipped: every id below `xmax` that isn't in the
    /// snapshot's running list has finished, so its rows are already
    /// visible or never will be. A running id below the horizon is, by the
    /// rule above, another database's, and a transaction can only write
    /// the database its backend is connected to (a backend never changes
    /// database, and an id belongs to one backend). Matching by exact id
    /// can't be stale: an id that ended is found nowhere and counts as
    /// ours. So every row below the horizon is final when read. Ids at or
    /// above `xmax` aren't read at all.
    ///
    /// # Errors
    /// The database failed.
    pub async fn after(&self, cursor: Cursor, limit: i64) -> Result<Vec<Stored>, Error> {
        let rows = sqlx::query!(
            r#"WITH snap AS (SELECT pg_current_snapshot() AS s),
               elsewhere AS (
                 SELECT a.backend_xid AS xid FROM pg_stat_activity a
                 WHERE a.backend_xid IS NOT NULL AND a.datid IS NOT NULL
                   AND a.datid <> (SELECT oid FROM pg_database
                                   WHERE datname = current_database())
                 UNION ALL
                 SELECT p.transaction FROM pg_prepared_xacts p
                 WHERE p.database <> current_database()
               ),
               horizon AS (
                 SELECT least(
                   pg_snapshot_xmax(snap.s),
                   (SELECT x FROM pg_snapshot_xip(snap.s) x
                    WHERE NOT EXISTS (SELECT 1 FROM elsewhere e WHERE e.xid = x::xid)
                    ORDER BY x LIMIT 1)
                 ) AS h
                 FROM snap
               )
               SELECT id, txid::text::int8 AS "txid!", aggregate_id, aggregate_seq, subject,
                      payload, (extract(epoch FROM created_at) * 1000)::int8 AS "created_ms!"
               FROM infra.outbox
               WHERE (txid, id) > ($1::int8::text::xid8, $2)
                 AND txid < (SELECT h FROM horizon)
               ORDER BY txid, id
               LIMIT $3"#,
            cursor.txid,
            cursor.id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Stored {
                id: r.id,
                txid: r.txid,
                aggregate: r.aggregate_id,
                aggregate_seq: r.aggregate_seq,
                subject: r.subject,
                payload: r.payload,
                created_at_ms: r.created_ms,
            })
            .collect())
    }

    /// Moves `consumer`'s cursor to `to` (never back), with the time of the
    /// last event it handled.
    ///
    /// # Errors
    /// The database failed.
    pub async fn advance(
        &self,
        consumer: &str,
        to: Cursor,
        watermark_ms: i64,
    ) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO infra.consumer_cursors AS c (consumer, txid, event_id, watermark_at)
             VALUES ($1, $2::int8::text::xid8, $3, to_timestamp($4::int8 / 1000.0))
             ON CONFLICT (consumer) DO UPDATE
               SET txid = EXCLUDED.txid, event_id = EXCLUDED.event_id,
                   watermark_at = EXCLUDED.watermark_at, updated_at = now()
               WHERE (c.txid, c.event_id) < (EXCLUDED.txid, EXCLUDED.event_id)",
            consumer,
            to.txid,
            to.id,
            watermark_ms
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Deletes up to `limit` events every reader has passed; none while
    /// there is no reader. How many it deleted.
    ///
    /// # Errors
    /// The database failed.
    pub async fn prune(&self, limit: i64) -> Result<u64, Error> {
        let done = sqlx::query!(
            "WITH slowest AS (
               SELECT txid, event_id FROM infra.consumer_cursors
               ORDER BY txid, event_id LIMIT 1
             )
             DELETE FROM infra.outbox o
             WHERE o.id IN (
               SELECT x.id FROM infra.outbox x, slowest s
               WHERE (x.txid, x.id) <= (s.txid, s.event_id)
               ORDER BY x.txid, x.id LIMIT $1
             )",
            limit
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }

    /// How far each reader is behind.
    ///
    /// # Errors
    /// The database failed.
    pub async fn lag(&self) -> Result<Vec<Lag>, Error> {
        let rows = sqlx::query!(
            r#"SELECT c.consumer, l.behind AS "behind!", l.oldest_age_ms
               FROM infra.consumer_cursors c
               CROSS JOIN LATERAL (
                 SELECT count(*)::int8 AS behind,
                        (extract(epoch FROM now() - min(created_at)) * 1000)::int8 AS oldest_age_ms
                 FROM (SELECT created_at FROM infra.outbox o
                       WHERE (o.txid, o.id) > (c.txid, c.event_id)
                       ORDER BY o.txid, o.id LIMIT $1) b
               ) l
               ORDER BY c.consumer"#,
            LAG_COUNT_MAX
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Lag {
                consumer: r.consumer,
                behind: r.behind,
                oldest_age_ms: r.oldest_age_ms,
            })
            .collect())
    }
}

/// FNV-1a of `name`: a stable lock key per consumer.
fn fnv(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}
