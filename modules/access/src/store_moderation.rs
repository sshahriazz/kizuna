//! Moderation's facts (slice 10.4; docs/03 §5.3): bans and timeouts in
//! the caller's transaction (so a ban leaves the workspace with directory's
//! leaving, and the audit entry joins it, 10.5), the bans list, automod's
//! rules, and the messages the word filter held. Who may act on whom is
//! the caller's to check first ([`crate::Authorizer`] and
//! [`Store::highest_position`]).

use kizuna_contract_authz::tuple;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Store, future, reason};
use crate::Error;
use crate::outbox::Change;

/// A ban in force (or just lifted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanRow {
    pub principal: Uuid,
    pub reason: Option<String>,
    pub banned_by: Uuid,
    pub banned_at_ms: i64,
}

/// A timeout in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeoutRow {
    pub principal: Uuid,
    pub until_ms: i64,
    pub reason: Option<String>,
    pub set_by: Uuid,
}

/// A workspace's automod rules as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomodRow {
    pub block_links: bool,
    pub new_member_minutes: i32,
    pub word_filter: bool,
    pub words: Vec<String>,
}

/// A message held for review, sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRow {
    pub id: Uuid,
    pub workspace: Uuid,
    pub channel: Uuid,
    pub author: Uuid,
    pub key_id: Uuid,
    pub body_ct: Vec<u8>,
    pub body_nonce: Vec<u8>,
    pub reply_to: Option<Uuid>,
    pub attachments: Vec<Uuid>,
    pub matched: String,
    pub status: String,
    pub decided_by: Option<Uuid>,
    pub decided_at_ms: Option<i64>,
    pub reason: Option<String>,
    pub message_id: Option<Uuid>,
}

impl Store {
    /// Bans `principal`, in the caller's transaction: their roles, grants
    /// and channel access go too. `None`: banned already (nothing done).
    ///
    /// # Errors
    /// [`Error::Invalid`] for a reason over 512 characters.
    pub async fn ban_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<Option<Vec<Change>>, Error> {
        reason(why)?;
        let made = sqlx::query!(
            "INSERT INTO access.bans (workspace_id, principal_id, during, reason, banned_by)
             SELECT $1, $2, tstzrange(now(), NULL), $3, $4
             WHERE NOT EXISTS (SELECT 1 FROM access.bans
                               WHERE workspace_id = $1 AND principal_id = $2 AND upper_inf(during))",
            workspace,
            principal,
            why,
            by
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if made == 0 {
            return Ok(None);
        }
        let mut changes = Self::forget_person(conn, workspace, principal).await?;
        changes.push(Change::touch(tuple::banned(
            &workspace.to_string(),
            &principal.to_string(),
        )));
        Ok(Some(changes))
    }

    /// Lifts `principal`'s ban (kept in the history), in the caller's
    /// transaction: the ban lifted, or `None` when there was none.
    ///
    /// # Errors
    /// The database failed.
    pub async fn lift_ban_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
        by: Uuid,
    ) -> Result<Option<(BanRow, Change)>, Error> {
        let lifted = sqlx::query!(
            r#"UPDATE access.bans SET during = tstzrange(lower(during), now()), lifted_by = $3
               WHERE workspace_id = $1 AND principal_id = $2 AND upper_inf(during)
               RETURNING reason, banned_by,
                         (extract(epoch FROM lower(during)) * 1000)::int8 AS "banned_at_ms!""#,
            workspace,
            principal,
            by
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(lifted.map(|r| {
            (
                BanRow {
                    principal,
                    reason: r.reason,
                    banned_by: r.banned_by,
                    banned_at_ms: r.banned_at_ms,
                },
                Change::delete(tuple::banned(
                    &workspace.to_string(),
                    &principal.to_string(),
                )),
            )
        }))
    }

    /// Times `principal` out until `until_ms`, replacing a timeout in
    /// force, in the caller's transaction.
    ///
    /// # Errors
    /// [`Error::Invalid`] for an end in the past or a long reason.
    pub async fn time_out_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
        until_ms: i64,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<Change, Error> {
        future(Some(until_ms))?;
        reason(why)?;
        sqlx::query!(
            "UPDATE access.timeouts SET during = tstzrange(lower(during), now())
             WHERE workspace_id = $1 AND principal_id = $2 AND during @> now()",
            workspace,
            principal
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "INSERT INTO access.timeouts (workspace_id, principal_id, during, reason, set_by)
             VALUES ($1, $2, tstzrange(now(), to_timestamp($3::bigint / 1000.0)), $4, $5)",
            workspace,
            principal,
            until_ms,
            why,
            by
        )
        .execute(&mut *conn)
        .await?;
        Ok(Change::touch(tuple::timed_out(
            &workspace.to_string(),
            &principal.to_string(),
            until_ms,
        )))
    }

    /// Ends `principal`'s timeout now, in the caller's transaction; `None`
    /// when there was none.
    ///
    /// # Errors
    /// The database failed.
    pub async fn end_time_out_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<Option<Change>, Error> {
        let ended = sqlx::query!(
            "UPDATE access.timeouts SET during = tstzrange(lower(during), now())
             WHERE workspace_id = $1 AND principal_id = $2 AND during @> now()",
            workspace,
            principal
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok((ended > 0).then(|| {
            Change::delete(tuple::timed_out(
                &workspace.to_string(),
                &principal.to_string(),
                0,
            ))
        }))
    }

    /// The bans in force, newest first, after `before` (banned at, person),
    /// at most `limit`, and how many there are.
    ///
    /// # Errors
    /// The database failed.
    pub async fn bans(
        &self,
        workspace: Uuid,
        before: Option<(i64, Uuid)>,
        limit: i64,
    ) -> Result<(Vec<BanRow>, i64), Error> {
        let (before_ms, before_id) = before.unzip();
        let rows = sqlx::query!(
            r#"SELECT principal_id, reason, banned_by,
                      (extract(epoch FROM lower(during)) * 1000)::int8 AS "banned_at_ms!"
               FROM access.bans
               WHERE workspace_id = $1 AND upper_inf(during)
                 AND ($2::int8 IS NULL
                      OR ((extract(epoch FROM lower(during)) * 1000)::int8, principal_id) < ($2, $3::uuid))
               ORDER BY lower(during) DESC, principal_id DESC
               LIMIT $4"#,
            workspace,
            before_ms,
            before_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM access.bans
               WHERE workspace_id = $1 AND upper_inf(during)"#,
            workspace
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((
            rows.into_iter()
                .map(|r| BanRow {
                    principal: r.principal_id,
                    reason: r.reason,
                    banned_by: r.banned_by,
                    banned_at_ms: r.banned_at_ms,
                })
                .collect(),
            total,
        ))
    }

    /// Every timeout in force, soonest to end first.
    ///
    /// # Errors
    /// The database failed.
    pub async fn timeouts(&self, workspace: Uuid) -> Result<Vec<TimeoutRow>, Error> {
        Ok(sqlx::query_as!(
            TimeoutRow,
            r#"SELECT principal_id AS principal,
                      (extract(epoch FROM upper(during)) * 1000)::int8 AS "until_ms!",
                      reason, set_by
               FROM access.timeouts
               WHERE workspace_id = $1 AND during @> now()
               ORDER BY upper(during), principal_id"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// `workspace`'s automod rules, if set (else its kind's defaults).
    ///
    /// # Errors
    /// The database failed.
    pub async fn automod(&self, workspace: Uuid) -> Result<Option<AutomodRow>, Error> {
        Ok(sqlx::query_as!(
            AutomodRow,
            "SELECT block_links, new_member_minutes, word_filter, words
             FROM access.automod_rules WHERE workspace_id = $1",
            workspace
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Sets `workspace`'s automod rules, in the caller's transaction.
    ///
    /// # Errors
    /// The database failed (or the rules are out of range).
    pub async fn set_automod_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        rules: &AutomodRow,
        by: Uuid,
    ) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO access.automod_rules
               (workspace_id, block_links, new_member_minutes, word_filter, words, updated_by)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (workspace_id) DO UPDATE
               SET block_links = EXCLUDED.block_links,
                   new_member_minutes = EXCLUDED.new_member_minutes,
                   word_filter = EXCLUDED.word_filter, words = EXCLUDED.words,
                   updated_by = EXCLUDED.updated_by, updated_at = now()",
            workspace,
            rules.block_links,
            rules.new_member_minutes,
            rules.word_filter,
            &rules.words,
            by
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// Keeps a held message (sealed by the caller), in the caller's
    /// transaction (with its data key settled).
    ///
    /// # Errors
    /// The database failed.
    pub async fn hold_in(conn: &mut PgConnection, held: &HeldRow) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO access.held_messages
               (id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                reply_to_id, attachment_ids, rule, matched)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'word_filter', $10)",
            held.id,
            held.workspace,
            held.channel,
            held.author,
            held.key_id,
            &held.body_ct,
            &held.body_nonce,
            held.reply_to,
            &held.attachments,
            held.matched
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// `workspace`'s pending held messages, oldest first, after `after`, at
    /// most `limit`, and how many are pending.
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_messages(
        &self,
        workspace: Uuid,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<(Vec<HeldRow>, i64), Error> {
        let rows = sqlx::query!(
            r#"SELECT id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                      reply_to_id, attachment_ids, matched, status, decided_by,
                      (extract(epoch FROM decided_at) * 1000)::int8 AS decided_at_ms,
                      reason, message_id
               FROM access.held_messages
               WHERE workspace_id = $1 AND status = 'pending' AND ($2::uuid IS NULL OR id > $2)
               ORDER BY id LIMIT $3"#,
            workspace,
            after,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM access.held_messages
               WHERE workspace_id = $1 AND status = 'pending'"#,
            workspace
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((
            rows.into_iter()
                .map(|r| HeldRow {
                    id: r.id,
                    workspace: r.workspace_id,
                    channel: r.channel_id,
                    author: r.author_id,
                    key_id: r.key_id,
                    body_ct: r.body_ct,
                    body_nonce: r.body_nonce,
                    reply_to: r.reply_to_id,
                    attachments: r.attachment_ids,
                    matched: r.matched,
                    status: r.status,
                    decided_by: r.decided_by,
                    decided_at_ms: r.decided_at_ms,
                    reason: r.reason,
                    message_id: r.message_id,
                })
                .collect(),
            total,
        ))
    }

    /// One held message, locked for its decision, in the caller's
    /// transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn held_one_in(conn: &mut PgConnection, id: Uuid) -> Result<Option<HeldRow>, Error> {
        let row = sqlx::query!(
            r#"SELECT id, workspace_id, channel_id, author_id, key_id, body_ct, body_nonce,
                      reply_to_id, attachment_ids, matched, status, decided_by,
                      (extract(epoch FROM decided_at) * 1000)::int8 AS decided_at_ms,
                      reason, message_id
               FROM access.held_messages WHERE id = $1 FOR UPDATE"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| HeldRow {
            id: r.id,
            workspace: r.workspace_id,
            channel: r.channel_id,
            author: r.author_id,
            key_id: r.key_id,
            body_ct: r.body_ct,
            body_nonce: r.body_nonce,
            reply_to: r.reply_to_id,
            attachments: r.attachment_ids,
            matched: r.matched,
            status: r.status,
            decided_by: r.decided_by,
            decided_at_ms: r.decided_at_ms,
            reason: r.reason,
            message_id: r.message_id,
        }))
    }

    /// Decides a pending held message, in the caller's transaction:
    /// approved (posted as `message_id`) or rejected (its body emptied).
    /// Whether it was pending.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a long reason.
    pub async fn decide_held_in(
        conn: &mut PgConnection,
        id: Uuid,
        approved: Option<Uuid>,
        why: Option<&str>,
        by: Uuid,
    ) -> Result<bool, Error> {
        reason(why)?;
        let done = sqlx::query!(
            "UPDATE access.held_messages
             SET status = CASE WHEN $2::uuid IS NULL THEN 'rejected' ELSE 'approved' END,
                 message_id = $2, reason = $3, decided_by = $4, decided_at = now(),
                 body_ct = CASE WHEN $2::uuid IS NULL THEN ''::bytea ELSE body_ct END
             WHERE id = $1 AND status = 'pending'",
            id,
            approved,
            why,
            by
        )
        .execute(&mut *conn)
        .await?
        .rows_affected();
        Ok(done > 0)
    }
}
