//! Reading the audit log as people do: a person's own events (3.5,
//! Security activity), newest first, a page at a time. Pages are ordered
//! and cut by the millisecond (what the cursor carries), then the id, so
//! events within one millisecond are neither skipped nor repeated. A
//! person's events are few (one index range on `audit_by_actor`), so the
//! sort is cheap.

use uuid::Uuid;

use crate::{Audit, Error};

/// Where a page ends: the last event's time and id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub occurred_at_ms: i64,
    pub id: Uuid,
}

/// An event as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: Uuid,
    pub occurred_at_ms: i64,
    pub action: String,
    pub source: String,
    pub count: i32,
    pub details: String,
    /// What it was about (a session, for sign-ins and sign-outs).
    pub target: Option<Uuid>,
}

impl Audit {
    /// `actor`'s own events among `actions`, from the last `days`, newest
    /// first: `limit` of them before `before`, and how many match in all
    /// (counted up to `cap`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn own_events(
        &self,
        actor: Uuid,
        actions: &[&str],
        days: i32,
        before: Option<Cursor>,
        limit: i64,
        cap: i64,
    ) -> Result<(Vec<Row>, i64), Error> {
        let actions: Vec<String> = actions.iter().map(|a| (*a).to_owned()).collect();
        let (before_ms, before_id) =
            before.map_or((None, None), |c| (Some(c.occurred_at_ms), Some(c.id)));
        let rows = sqlx::query!(
            r#"SELECT id, floor(extract(epoch FROM occurred_at) * 1000)::bigint AS "ms!", action,
                      source, count, details::text AS "details!", target_id
               FROM audit.events
               WHERE actor_id = $1 AND action = ANY($2)
                 AND occurred_at > now() - make_interval(days => $3)
                 AND ($4::bigint IS NULL
                      OR (floor(extract(epoch FROM occurred_at) * 1000)::bigint, id) < ($4::bigint, $5::uuid))
               ORDER BY floor(extract(epoch FROM occurred_at) * 1000) DESC, id DESC
               LIMIT $6"#,
            actor,
            &actions,
            days,
            before_ms,
            before_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM (
                 SELECT 1 FROM audit.events
                 WHERE actor_id = $1 AND action = ANY($2)
                   AND occurred_at > now() - make_interval(days => $3)
                 LIMIT $4) capped"#,
            actor,
            &actions,
            days,
            cap
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((
            rows.into_iter()
                .map(|r| Row {
                    id: r.id,
                    occurred_at_ms: r.ms,
                    action: r.action,
                    source: r.source,
                    count: r.count,
                    details: r.details,
                    target: r.target_id,
                })
                .collect(),
            total,
        ))
    }
}
