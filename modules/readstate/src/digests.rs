//! The email digest's setting and schedule (slice 13.4; docs/03 §5.6):
//! never, daily or weekly, on the global preferences row; while it is on,
//! `readstate.digests` holds when the next one is due (08:00 in the
//! person's time zone, `readstate.digest_next`) and when the last went.
//!
//! What a digest says is the app's to gather; this module answers which
//! are due, what is unread since the last one, and moves the schedule on.
//! A digest is done once ([`ReadStates::digest_done`] only moves the time
//! it was due for).

use uuid::Uuid;

use crate::{Error, ReadStates};

/// How often.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Digest {
    Never,
    Daily,
    Weekly,
}

impl Digest {
    fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "daily" => Self::Daily,
            "weekly" => Self::Weekly,
            _ => Self::Never,
        }
    }
}

/// One due, as its job needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    pub every: Digest,
    /// What is new since (Unix ms): the last one, or a period before this.
    pub since_ms: i64,
}

/// An unread mention or reply in the inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnreadMention {
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    /// The message (its text is the app's to open).
    pub message: Uuid,
    pub actor: Uuid,
    /// A reply to them (else a mention).
    pub reply: bool,
}

impl ReadStates {
    /// Sets `principal`'s digest; on, its first one is due at the next
    /// 08:00 in `timezone`. `false` (nothing kept) when the database
    /// doesn't know the time zone. One transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_digest(
        &self,
        principal: Uuid,
        every: Digest,
        timezone: &str,
    ) -> Result<bool, Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "INSERT INTO readstate.notification_prefs (principal_id, scope_kind, scope_id, email_digest)
             VALUES ($1, 0, '00000000-0000-0000-0000-000000000000', $2)
             ON CONFLICT (principal_id, scope_kind, scope_id) DO UPDATE
               SET email_digest = EXCLUDED.email_digest, updated_at = now()",
            principal,
            every.as_str(),
        )
        .execute(&mut *tx)
        .await?;
        if every == Digest::Never {
            sqlx::query!(
                "DELETE FROM readstate.digests WHERE principal_id = $1",
                principal
            )
            .execute(&mut *tx)
            .await?;
        } else {
            let kept = sqlx::query!(
                "INSERT INTO readstate.digests (principal_id, timezone, due_at)
                 SELECT $1, $3, readstate.digest_next($2, $3, now())
                 WHERE EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $3)
                 ON CONFLICT (principal_id) DO UPDATE
                   SET timezone = EXCLUDED.timezone, due_at = EXCLUDED.due_at",
                principal,
                every.as_str(),
                timezone,
            )
            .execute(&mut *tx)
            .await?;
            if kept.rows_affected() == 0 {
                return Ok(false);
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    /// `principal`'s digest setting (never until chosen).
    ///
    /// # Errors
    /// The database failed.
    pub async fn digest(&self, principal: Uuid) -> Result<Digest, Error> {
        let every = sqlx::query_scalar!(
            "SELECT email_digest FROM readstate.notification_prefs
             WHERE principal_id = $1 AND scope_kind = 0",
            principal
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        Ok(every.as_deref().map_or(Digest::Never, Digest::parse))
    }

    /// Up to `limit` digests due now, oldest first: who, and the time it
    /// was due (Unix ms; its job's key).
    ///
    /// # Errors
    /// The database failed.
    pub async fn due_digests(&self, limit: i64) -> Result<Vec<(Uuid, i64)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT principal_id, (extract(epoch FROM due_at) * 1000)::int8 AS "due_ms!"
               FROM readstate.digests WHERE due_at <= now()
               ORDER BY due_at LIMIT $1"#,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.principal_id, r.due_ms))
            .collect())
    }

    /// `principal`'s digest due at `due_ms`, if it still is (not done,
    /// not turned off or moved since).
    ///
    /// # Errors
    /// The database failed.
    pub async fn digest_due(&self, principal: Uuid, due_ms: i64) -> Result<Option<Due>, Error> {
        let row = sqlx::query!(
            r#"SELECT p.email_digest AS "every!",
                      (extract(epoch FROM coalesce(d.sent_at, d.due_at - CASE p.email_digest
                          WHEN 'weekly' THEN interval '7 days' ELSE interval '1 day' END))
                       * 1000)::int8 AS "since_ms!"
               FROM readstate.digests d
               JOIN readstate.notification_prefs p
                 ON p.principal_id = d.principal_id AND p.scope_kind = 0
               WHERE d.principal_id = $1 AND d.due_at <= now()
                 AND (extract(epoch FROM d.due_at) * 1000)::int8 = $2
                 AND p.email_digest IN ('daily', 'weekly')"#,
            principal,
            due_ms
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Due {
            every: Digest::parse(&r.every),
            since_ms: r.since_ms,
        }))
    }

    /// Marks `principal`'s digest due at `due_ms` done and schedules the
    /// next; `false` when it was done already (or changed).
    ///
    /// # Errors
    /// The database failed.
    pub async fn digest_done(&self, principal: Uuid, due_ms: i64) -> Result<bool, Error> {
        let done = sqlx::query!(
            "UPDATE readstate.digests d
             SET sent_at = now(), due_at = readstate.digest_next(p.email_digest, d.timezone, now())
             FROM readstate.notification_prefs p
             WHERE d.principal_id = $1 AND (extract(epoch FROM d.due_at) * 1000)::int8 = $2
               AND p.principal_id = d.principal_id AND p.scope_kind = 0
               AND p.email_digest IN ('daily', 'weekly')",
            principal,
            due_ms
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// `principal`'s unread mentions and replies told since `since_ms`,
    /// newest first, at most `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unread_since(
        &self,
        principal: Uuid,
        since_ms: i64,
        limit: i64,
    ) -> Result<Vec<UnreadMention>, Error> {
        let rows = sqlx::query!(
            "SELECT workspace_id, channel_id, message_id, actor_id, kind FROM readstate.notifications
             WHERE principal_id = $1 AND read_at IS NULL AND kind IN (1, 2)
               AND id >= readstate.uuidv7_floor(to_timestamp($2::int8 / 1000.0))
             ORDER BY id DESC LIMIT $3",
            principal,
            since_ms,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| UnreadMention {
                workspace: r.workspace_id,
                channel: r.channel_id,
                message: r.message_id,
                actor: r.actor_id,
                reply: r.kind == crate::notifications::Kind::Reply.as_db(),
            })
            .collect())
    }
}
