//! The authz relay (docs/03 §5.3 step 3, ADR 028): sends committed
//! relationship changes to SpiceDB, per aggregate in commit order.
//!
//! - One relay runs at a time across all nodes: each run holds a
//!   transaction-level Postgres advisory lock, released when the run ends
//!   however it ends (another node's relay simply waits its turn).
//! - Each change (one `aggregate_seq`: one Postgres transaction) is one
//!   `WriteRelationships` call, so SpiceDB sees it whole. A relationship
//!   changed twice in it is sent once, as its last operation.
//! - `TOUCH` and `DELETE` are idempotent, and a change is marked applied
//!   only after SpiceDB has it, so a relay stopped anywhere (even between
//!   SpiceDB's answer and the mark) sends it again and nothing differs.
//! - A share whose end has passed is sent as a delete.
//! - Woken at commit; polls every second as a fallback.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use kizuna_contract_authz::spicedb::RelationshipUpdate;
use kizuna_contract_authz::tuple::Tuple;
use kizuna_kernel::{LongLived, Pace};
use sqlx::PgPool;
use uuid::Uuid;

use crate::live::Live;
use crate::outbox::Op;
use crate::spicedb::Sink;
use crate::{Error, metrics, now_ms};

/// `pg_advisory_lock` key of the one relay ("kizuna authz relay").
const LOCK: i64 = 0x6b69_7a75_6e61_0001;
/// SpiceDB's default limit of updates in one write.
const MAX_UPDATES: usize = 1_000;
const POLL: Duration = Duration::from_secs(1);

pub struct Relay {
    pool: PgPool,
    sink: Arc<dyn Sink>,
    live: Arc<Live>,
}

/// One change as stored.
struct Row {
    seq: i64,
    op: Op,
    tuple: Tuple,
}

/// The last operation per relationship, in first-seen order.
fn last_ops(rows: &[Row], now: i64) -> Vec<RelationshipUpdate> {
    let mut order: Vec<&Tuple> = Vec::new();
    let mut last: HashMap<_, (Op, &Tuple)> = HashMap::new();
    for r in rows {
        let key = r.tuple.key();
        if last.insert(key, (r.op, &r.tuple)).is_none() {
            order.push(&r.tuple);
        }
    }
    order
        .into_iter()
        .map(|t| {
            let (op, latest) = last[&t.key()];
            let ended = latest.expires_at_ms.is_some_and(|end| end <= now);
            if op == Op::Delete || ended {
                latest.delete()
            } else {
                latest.touch()
            }
        })
        .collect()
}

impl Relay {
    pub(crate) fn new(pool: PgPool, sink: Arc<dyn Sink>, live: Arc<Live>) -> Self {
        Self { pool, sink, live }
    }

    /// Applies what is pending; returns how many changes it applied (0 too
    /// while another relay runs).
    ///
    /// # Errors
    /// Postgres or SpiceDB failed; what was applied stays applied.
    pub async fn run_once(&mut self) -> Result<usize, Error> {
        if !self.live.seeded() {
            seed(&self.pool, &self.live).await?;
        }
        // Held until this run ends (dropped: rolled back, lock released).
        let mut turn = self.pool.begin().await?;
        let mine = sqlx::query_scalar!(r#"SELECT pg_try_advisory_xact_lock($1) AS "mine!""#, LOCK)
            .fetch_one(&mut *turn)
            .await?;
        if !mine {
            return Ok(0);
        }
        // Rolled back here, failed or not: a dropped transaction only
        // queues its rollback, so its pooled connection would keep the turn
        // until reused, and the next run would find "another relay".
        let done = self.apply_pending().await;
        let let_go = turn.rollback().await;
        let applied = done?;
        let_go?;
        Ok(applied)
    }

    /// Applies up to 64 aggregates' pending changes (during the turn).
    async fn apply_pending(&self) -> Result<usize, Error> {
        let heads = sqlx::query!(
            "SELECT aggregate_id, applied_seq FROM access.authz_heads
             WHERE applied_seq < last_seq ORDER BY updated_at LIMIT 64"
        )
        .fetch_all(&self.pool)
        .await?;
        let mut applied = 0;
        for head in heads {
            applied += self.apply(head.aggregate_id, head.applied_seq).await?;
        }
        let pending = sqlx::query_scalar!(
            r#"SELECT coalesce(sum(last_seq - applied_seq), 0)::bigint AS "n!"
               FROM access.authz_heads WHERE applied_seq < last_seq"#
        )
        .fetch_one(&self.pool)
        .await?;
        metrics::pending(u64::try_from(pending).unwrap_or(0));
        metrics::applied(applied as u64);
        Ok(applied)
    }

    async fn apply(&self, aggregate: Uuid, applied_seq: i64) -> Result<usize, Error> {
        let rows = sqlx::query!(
            r#"SELECT aggregate_seq, resource_type, resource_id, relation, subject_type,
                      subject_id, subject_relation, op,
                      (extract(epoch FROM expires_at) * 1000)::bigint AS expires_ms
               FROM access.authz_outbox
               WHERE aggregate_id = $1 AND aggregate_seq > $2
               ORDER BY aggregate_seq, id"#,
            aggregate,
            applied_seq
        )
        .fetch_all(&self.pool)
        .await?;
        let mut parsed = Vec::with_capacity(rows.len());
        for r in rows {
            let tuple = Tuple::from_parts(
                (&r.resource_type, &r.resource_id.to_string()),
                &r.relation,
                (
                    &r.subject_type,
                    &r.subject_id.to_string(),
                    r.subject_relation.as_deref().unwrap_or_default(),
                ),
                r.expires_ms,
            );
            let (Some(tuple), Some(op)) = (tuple, Op::from_name(&r.op)) else {
                return Err(Error::Invalid(format!(
                    "outbox row {aggregate}/{} isn't a relationship kizuna writes",
                    r.aggregate_seq
                )));
            };
            parsed.push(Row {
                seq: r.aggregate_seq,
                op,
                tuple,
            });
        }
        let mut done = 0;
        for change in parsed.chunk_by(|a, b| a.seq == b.seq) {
            let seq = change[0].seq;
            let mut token = None;
            for updates in last_ops(change, now_ms()).chunks(MAX_UPDATES) {
                token = Some(
                    self.sink
                        .write(updates.to_vec())
                        .await
                        .map_err(Error::Unavailable)?,
                );
            }
            let mut tx = self.pool.begin().await?;
            sqlx::query!(
                "UPDATE access.authz_heads
                 SET applied_seq = GREATEST(applied_seq, $2), zedtoken = coalesce($3, zedtoken),
                     updated_at = now()
                 WHERE aggregate_id = $1",
                aggregate,
                seq,
                token.as_deref()
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query!(
                "DELETE FROM access.authz_outbox WHERE aggregate_id = $1 AND aggregate_seq <= $2",
                aggregate,
                seq
            )
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            self.live.applied(aggregate, seq, token);
            done += 1;
        }
        Ok(done)
    }
}

/// Reads the changes committed and not yet in SpiceDB, so the authorizer
/// denies there until they are (any process, at start).
pub(crate) async fn seed(pool: &PgPool, live: &Live) -> Result<(), Error> {
    let unapplied: Vec<(Uuid, i64)> = sqlx::query!(
        "SELECT aggregate_id, last_seq FROM access.authz_heads WHERE applied_seq < last_seq"
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|h| (h.aggregate_id, h.last_seq))
    .collect();
    live.seed(&unapplied);
    Ok(())
}

impl LongLived for Relay {
    async fn step(&mut self) -> Pace {
        match self.run_once().await {
            Ok(n) if n > 0 => Pace::Now,
            Ok(_) => {
                tokio::select! {
                    () = self.live.wake.notified() => {}
                    () = tokio::time::sleep(POLL) => {}
                }
                Pace::Now
            }
            Err(e) => {
                tracing::warn!(error = %e, "authz relay: will retry");
                Pace::After(POLL)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use kizuna_contract_authz::spicedb::relationship_update::Operation;
    use kizuna_contract_authz::tuple::{self, Subject};
    use kizuna_contract_authz::{Capability, Rule};

    use super::*;

    #[test]
    fn a_relationship_changed_twice_is_sent_once_as_its_last_change() {
        let grant = tuple::grant("w", Capability::BanMembers, &Subject::User("u".into()));
        let access = tuple::access("c", Rule::Viewer, &Subject::User("u".into()));
        let rows = [
            Row {
                seq: 1,
                op: Op::Touch,
                tuple: grant.clone(),
            },
            Row {
                seq: 1,
                op: Op::Touch,
                tuple: access.clone(),
            },
            Row {
                seq: 1,
                op: Op::Delete,
                tuple: grant.clone(),
            },
        ];
        let sent = last_ops(&rows, 0);
        assert_eq!(sent, vec![grant.delete(), access.touch()]);
    }

    #[test]
    fn a_share_already_over_is_sent_as_a_delete() {
        let share = tuple::access("c", Rule::Poster, &Subject::User("u".into())).until(Some(1_000));
        let rows = [Row {
            seq: 1,
            op: Op::Touch,
            tuple: share,
        }];
        assert_eq!(
            last_ops(&rows, 2_000)[0].operation,
            Operation::Delete as i32
        );
        assert_eq!(last_ops(&rows, 500)[0].operation, Operation::Touch as i32);
    }
}
