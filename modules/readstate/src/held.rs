//! Alerts held through the do not disturb schedule (follow-up of slice
//! 13.3; docs/03 §5.6): when each person's window ends, and what it held.
//!
//! - **Not stored:** what a window held is counted from the inbox when it
//!   ends ([`ReadStates::held_between`]), which has every notification
//!   (written with its cause, so it survives a restart).
//! - **The window** (`readstate.dnd_summaries`, one row per person whose
//!   schedule has one): when holding began and when the summary is due,
//!   planned by `readstate.dnd_plan` when the schedule is kept
//!   ([`ReadStates::set_schedule`]) and after each summary
//!   ([`ReadStates::dnd_summarised`]), from `readstate.dnd_window`, in the
//!   schedule's own time zone (migration 0006).

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::{Error, ReadStates, Schedule};

/// A window whose summary is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DndEnded {
    pub principal: Uuid,
    /// Holding since (Unix ms).
    pub from_ms: i64,
    /// Ended (Unix ms; the row's key).
    pub due_ms: i64,
    /// Their schedule lets urgent mentions through (those weren't held).
    pub urgent: bool,
}

/// What a window held in one channel: unread inbox items told inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldIn {
    pub channel: Uuid,
    /// None: a DM.
    pub workspace: Option<Uuid>,
    /// Mentions and replies.
    pub mentions: i64,
    pub reactions: i64,
}

/// A schedule's window at a time: the one it is in, else the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// Unix ms; `i64::MIN` for a schedule always on.
    pub starts_ms: i64,
    /// Unix ms; `i64::MAX` for a schedule always on.
    pub ends_ms: i64,
}

impl ReadStates {
    /// Up to `limit` windows whose summary is due now, oldest first.
    ///
    /// # Errors
    /// The database failed.
    pub async fn dnd_ends_due(&self, limit: i64) -> Result<Vec<DndEnded>, Error> {
        let rows = sqlx::query!(
            r#"SELECT d.principal_id,
                      (extract(epoch FROM d.from_at) * 1000)::int8 AS "from_ms!",
                      (extract(epoch FROM d.due_at) * 1000)::int8 AS "due_ms!",
                      coalesce((p.dnd_schedule ->> 'urgent')::bool, false) AS "urgent!"
               FROM readstate.dnd_summaries d
               LEFT JOIN readstate.notification_prefs p
                 ON p.principal_id = d.principal_id AND p.scope_kind = 0
               WHERE d.due_at <= now()
               ORDER BY d.due_at LIMIT $1"#,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| DndEnded {
                principal: r.principal_id,
                from_ms: r.from_ms,
                due_ms: r.due_ms,
                urgent: r.urgent,
            })
            .collect())
    }

    /// Marks `principal`'s window due at `due_ms` summarised and plans the
    /// next; `false` when it was done already (or changed since). One
    /// transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn dnd_summarised(&self, principal: Uuid, due_ms: i64) -> Result<bool, Error> {
        let mut tx = self.pool.begin().await?;
        let done = sqlx::query!(
            "DELETE FROM readstate.dnd_summaries
             WHERE principal_id = $1 AND due_at <= now()
               AND (extract(epoch FROM due_at) * 1000)::int8 = $2",
            principal,
            due_ms
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        sqlx::query!(
            "SELECT readstate.dnd_plan($1, to_timestamp($2::int8 / 1000.0))",
            principal,
            due_ms
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// `principal`'s unread inbox items told between `from_ms` and
    /// `to_ms`, counted per channel (at most `limit` channels).
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_between(
        &self,
        principal: Uuid,
        (from_ms, to_ms): (i64, i64),
        limit: i64,
    ) -> Result<Vec<HeldIn>, Error> {
        let rows = sqlx::query!(
            r#"SELECT channel_id, workspace_id,
                      count(*) FILTER (WHERE kind IN (1, 2)) AS "mentions!",
                      count(*) FILTER (WHERE kind = 3) AS "reactions!"
               FROM readstate.notifications
               WHERE principal_id = $1 AND read_at IS NULL
                 AND id >= readstate.uuidv7_floor(to_timestamp($2::int8 / 1000.0))
                 AND id < readstate.uuidv7_floor(to_timestamp($3::int8 / 1000.0))
               GROUP BY channel_id, workspace_id
               LIMIT $4"#,
            principal,
            from_ms,
            to_ms,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| HeldIn {
                channel: r.channel_id,
                workspace: r.workspace_id,
                mentions: r.mentions,
                reactions: r.reactions,
            })
            .collect())
    }

    /// Which of `places` (a channel and its workspace, none for a DM)
    /// `principal` takes no alerts in now: muted at any scope, or their
    /// nearest level there is nothing. One read.
    ///
    /// # Errors
    /// The database failed.
    pub async fn silenced_in(
        &self,
        principal: Uuid,
        places: &[(Uuid, Option<Uuid>)],
    ) -> Result<HashSet<Uuid>, Error> {
        if places.is_empty() {
            return Ok(HashSet::new());
        }
        let channels: Vec<Uuid> = places.iter().map(|(c, _)| *c).collect();
        let workspaces: Vec<Uuid> = places
            .iter()
            .map(|(_, w)| w.unwrap_or_else(Uuid::nil))
            .collect();
        let rows = sqlx::query_scalar!(
            r#"SELECT c.channel AS "channel!"
               FROM unnest($2::uuid[], $3::uuid[]) AS c(channel, workspace)
               WHERE EXISTS (SELECT 1 FROM readstate.notification_prefs q
                             WHERE q.principal_id = $1 AND q.muted_until > now()
                               AND (q.scope_kind = 0
                                    OR (q.scope_kind = 1 AND q.scope_id = c.workspace)
                                    OR (q.scope_kind = 2 AND q.scope_id = c.channel)))
                  OR (SELECT q.level FROM readstate.notification_prefs q
                      WHERE q.principal_id = $1 AND q.level IS NOT NULL
                        AND (q.scope_kind = 0
                             OR (q.scope_kind = 1 AND q.scope_id = c.workspace)
                             OR (q.scope_kind = 2 AND q.scope_id = c.channel))
                      ORDER BY q.scope_kind DESC LIMIT 1) = 'none'"#,
            principal,
            &channels,
            &workspaces
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// The window of `s` at `at_ms` (the one it is in, else the next);
    /// none when it is off or has no days. The database's reckoning, for
    /// tests and previews.
    ///
    /// # Errors
    /// The database failed (a time zone it doesn't know included).
    pub async fn dnd_window(&self, s: &Schedule, at_ms: i64) -> Result<Option<Window>, Error> {
        let row = sqlx::query!(
            r#"SELECT CASE WHEN isfinite(starts) THEN (extract(epoch FROM starts) * 1000)::int8
                           ELSE NULL END AS starts_ms,
                      CASE WHEN isfinite(ends) THEN (extract(epoch FROM ends) * 1000)::int8
                           ELSE NULL END AS ends_ms
               FROM readstate.dnd_window(
                 jsonb_build_object('enabled', $1::bool, 'from', $2::int, 'to', $3::int,
                                    'days', $4::int, 'urgent', $5::bool, 'timezone', $6::text),
                 to_timestamp($7::int8 / 1000.0))"#,
            s.enabled,
            s.from,
            s.to,
            s.days,
            s.urgent,
            s.timezone,
            at_ms,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Window {
            starts_ms: r.starts_ms.unwrap_or(i64::MIN),
            ends_ms: r.ends_ms.unwrap_or(i64::MAX),
        }))
    }

    /// The window each of `people` with a schedule on is in at `at_ms`,
    /// else their next (presence follows it); those without one aren't in
    /// the map. One read.
    ///
    /// # Errors
    /// The database failed.
    pub async fn windows_among(
        &self,
        people: &[Uuid],
        at_ms: i64,
    ) -> Result<HashMap<Uuid, Window>, Error> {
        if people.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"SELECT p.principal_id,
                      CASE WHEN isfinite(w.starts)
                           THEN (extract(epoch FROM w.starts) * 1000)::int8 END AS starts_ms,
                      CASE WHEN isfinite(w.ends)
                           THEN (extract(epoch FROM w.ends) * 1000)::int8 END AS ends_ms
               FROM readstate.notification_prefs p
               CROSS JOIN LATERAL readstate.dnd_window(p.dnd_schedule,
                                                       to_timestamp($2::int8 / 1000.0)) w
               WHERE p.principal_id = ANY($1) AND p.scope_kind = 0
                 AND p.dnd_schedule IS NOT NULL"#,
            people,
            at_ms
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let w = Window {
                    starts_ms: r.starts_ms.unwrap_or(i64::MIN),
                    ends_ms: r.ends_ms.unwrap_or(i64::MAX),
                };
                (r.principal_id, w)
            })
            .collect())
    }

    /// `principal`'s planned window: holding since and due (Unix ms; due
    /// `i64::MAX` for never), if any (tests and ops).
    ///
    /// # Errors
    /// The database failed.
    pub async fn dnd_planned(&self, principal: Uuid) -> Result<Option<(i64, i64)>, Error> {
        let row = sqlx::query!(
            r#"SELECT (extract(epoch FROM from_at) * 1000)::int8 AS "from_ms!",
                      CASE WHEN isfinite(due_at) THEN (extract(epoch FROM due_at) * 1000)::int8
                           ELSE NULL END AS due_ms
               FROM readstate.dnd_summaries WHERE principal_id = $1"#,
            principal
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| (r.from_ms, r.due_ms.unwrap_or(i64::MAX))))
    }
}
