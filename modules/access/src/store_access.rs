//! A channel's access list, the full editor (slice 10.2; docs/03 §5.3):
//! roles or people at a level (see, post, manage), for good or until a
//! time, on any channel (the base role seeing it is what makes it public);
//! and the mutes in force. Each change is relationships for the caller's
//! [`crate::outbox::record`], in the caller's transaction.

use std::collections::HashMap;

use kizuna_contract_authz::{Rule, tuple};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Level, Store};
use crate::outbox::Change;
use crate::{Error, Who};

/// One role or person on a channel's list, at the highest level its live
/// rules give, with that rule's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessEntry {
    pub who: Who,
    pub level: Level,
    pub until_ms: Option<i64>,
}

/// A mute in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MuteRow {
    pub principal: Uuid,
    pub until_ms: i64,
    pub reason: Option<String>,
    pub set_by: Uuid,
}

fn who_of(kind: i16, id: Uuid) -> Who {
    if kind == 0 {
        Who::Role(id)
    } else {
        Who::Person(id)
    }
}

/// The level live `rules` give, with the end of its highest rule.
fn level_of(rules: &[(String, Option<i64>)]) -> Option<(Level, Option<i64>)> {
    let names: Vec<String> = rules.iter().map(|(r, _)| r.clone()).collect();
    let level = Level::of(&names)?;
    let top = level.rules().last().map_or("", |r| r.name());
    let until = rules.iter().find(|(r, _)| r == top).and_then(|(_, u)| *u);
    Some((level, until))
}

impl Store {
    /// `who`'s level on `channel` and its end (rules that have ended don't
    /// count), in the caller's transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn level_of_in(
        conn: &mut PgConnection,
        channel: Uuid,
        who: Who,
    ) -> Result<Option<(Level, Option<i64>)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT rule, (extract(epoch FROM until) * 1000)::int8 AS until_ms
               FROM access.channel_access
               WHERE channel_id = $1 AND subject_kind = $2 AND subject_id = $3
                 AND (until IS NULL OR until > now())"#,
            channel,
            who.kind(),
            who.id()
        )
        .fetch_all(&mut *conn)
        .await?;
        let rules: Vec<(String, Option<i64>)> =
            rows.into_iter().map(|r| (r.rule, r.until_ms)).collect();
        Ok(level_of(&rules))
    }

    /// Puts `who` on `channel` at `level` until `until_ms` (`None`: for
    /// good), in the caller's transaction: the rules it needs are written
    /// (or their end changed), the others taken away. The changes, and
    /// the level before (`None`: not on it).
    ///
    /// # Errors
    /// The database failed.
    #[allow(clippy::too_many_arguments)] // one entry's every part
    pub async fn set_level_for_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        channel: Uuid,
        who: Who,
        level: Level,
        until_ms: Option<i64>,
        by: Uuid,
    ) -> Result<(Vec<Change>, Option<Level>), Error> {
        let rows = sqlx::query!(
            r#"SELECT rule, (extract(epoch FROM until) * 1000)::int8 AS until_ms,
                      (until IS NULL OR until > now()) AS "live!"
               FROM access.channel_access
               WHERE channel_id = $1 AND subject_kind = $2 AND subject_id = $3"#,
            channel,
            who.kind(),
            who.id()
        )
        .fetch_all(&mut *conn)
        .await?;
        let live: Vec<(String, Option<i64>)> = rows
            .iter()
            .filter(|r| r.live)
            .map(|r| (r.rule.clone(), r.until_ms))
            .collect();
        let before = level_of(&live).map(|(l, _)| l);
        let subject = who.subject();
        let mut changes = Vec::new();
        for rule in Rule::ALL {
            let wanted = level.rules().contains(&rule);
            let there = rows.iter().find(|r| r.rule == rule.name());
            if wanted {
                if there.is_some_and(|r| r.live && r.until_ms == until_ms) {
                    continue;
                }
                sqlx::query!(
                    "INSERT INTO access.channel_access
                       (channel_id, workspace_id, rule, subject_kind, subject_id, until, granted_by)
                     VALUES ($1, $2, $3, $4, $5, CASE WHEN $6::bigint IS NULL THEN NULL ELSE to_timestamp($6 / 1000.0) END, $7)
                     ON CONFLICT (channel_id, rule, subject_kind, subject_id) DO UPDATE
                       SET until = EXCLUDED.until, granted_by = EXCLUDED.granted_by, granted_at = now()",
                    channel,
                    workspace,
                    rule.name(),
                    who.kind(),
                    who.id(),
                    until_ms,
                    by
                )
                .execute(&mut *conn)
                .await?;
                changes.push(Change::touch(
                    tuple::access(&channel.to_string(), rule, &subject).until(until_ms),
                ));
            } else if there.is_some() {
                sqlx::query!(
                    "DELETE FROM access.channel_access
                     WHERE channel_id = $1 AND rule = $2 AND subject_kind = $3 AND subject_id = $4",
                    channel,
                    rule.name(),
                    who.kind(),
                    who.id()
                )
                .execute(&mut *conn)
                .await?;
                changes.push(Change::delete(tuple::access(
                    &channel.to_string(),
                    rule,
                    &subject,
                )));
            }
        }
        Ok((changes, before))
    }

    /// Takes `who` off `channel` (in the caller's transaction); a person
    /// keeps access through a role. The changes (none when they weren't
    /// on it).
    ///
    /// # Errors
    /// The database failed.
    pub async fn remove_who_in(
        conn: &mut PgConnection,
        channel: Uuid,
        who: Who,
    ) -> Result<Vec<Change>, Error> {
        let gone = sqlx::query_scalar!(
            "DELETE FROM access.channel_access
             WHERE channel_id = $1 AND subject_kind = $2 AND subject_id = $3
             RETURNING rule",
            channel,
            who.kind(),
            who.id()
        )
        .fetch_all(&mut *conn)
        .await?;
        let subject = who.subject();
        Ok(Rule::ALL
            .into_iter()
            .filter(|r| gone.iter().any(|g| g == r.name()))
            .map(|r| Change::delete(tuple::access(&channel.to_string(), r, &subject)))
            .collect())
    }

    /// `channel`'s list: each role or person on it now with their level
    /// and its end; roles first (most senior first), then people. One read
    /// on the primary key.
    ///
    /// # Errors
    /// The database failed.
    pub async fn access_list(&self, channel: Uuid) -> Result<Vec<AccessEntry>, Error> {
        let rows = sqlx::query!(
            r#"SELECT a.subject_kind, a.subject_id, a.rule,
                      (extract(epoch FROM a.until) * 1000)::int8 AS until_ms,
                      r.position AS "position?"
               FROM access.channel_access a
               LEFT JOIN access.roles r ON a.subject_kind = 0 AND r.id = a.subject_id
               WHERE a.channel_id = $1 AND (a.until IS NULL OR a.until > now())
               ORDER BY a.subject_kind, r.position DESC NULLS LAST, a.subject_id"#,
            channel
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out: Vec<AccessEntry> = Vec::new();
        let mut rules: Vec<(String, Option<i64>)> = Vec::new();
        let mut current: Option<Who> = None;
        let flush =
            |out: &mut Vec<AccessEntry>, who: Option<Who>, rules: &[(String, Option<i64>)]| {
                if let (Some(who), Some((level, until_ms))) = (who, level_of(rules)) {
                    out.push(AccessEntry {
                        who,
                        level,
                        until_ms,
                    });
                }
            };
        for r in rows {
            let who = who_of(r.subject_kind, r.subject_id);
            if current != Some(who) {
                flush(&mut out, current, &rules);
                rules.clear();
                current = Some(who);
            }
            rules.push((r.rule, r.until_ms));
        }
        flush(&mut out, current, &rules);
        Ok(out)
    }

    /// The mutes in force in `channel`, ending soonest first.
    ///
    /// # Errors
    /// The database failed.
    pub async fn mutes_of(&self, channel: Uuid) -> Result<Vec<MuteRow>, Error> {
        Ok(sqlx::query_as!(
            MuteRow,
            r#"SELECT principal_id AS principal,
                      (extract(epoch FROM upper(during)) * 1000)::int8 AS "until_ms!",
                      reason, set_by
               FROM access.channel_mutes
               WHERE channel_id = $1 AND during @> now()
               ORDER BY upper(during), principal_id"#,
            channel
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// What takes things away from `principal` in `workspace` now: their
    /// timeout's end, and each channel they are muted in with its end
    /// (effective permissions, 10.3: why something isn't allowed).
    ///
    /// # Errors
    /// The database failed.
    pub async fn sanctions(
        &self,
        workspace: Uuid,
        principal: Uuid,
    ) -> Result<(Option<i64>, HashMap<Uuid, i64>), Error> {
        let timed_out = sqlx::query_scalar!(
            r#"SELECT max((extract(epoch FROM upper(during)) * 1000)::int8) AS until_ms
               FROM access.timeouts
               WHERE workspace_id = $1 AND principal_id = $2 AND during @> now()"#,
            workspace,
            principal
        )
        .fetch_one(&self.pool)
        .await?;
        let mutes = sqlx::query!(
            r#"SELECT channel_id, (extract(epoch FROM upper(during)) * 1000)::int8 AS "until_ms!"
               FROM access.channel_mutes
               WHERE workspace_id = $1 AND principal_id = $2 AND during @> now()"#,
            workspace,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok((
            timed_out,
            mutes
                .into_iter()
                .map(|m| (m.channel_id, m.until_ms))
                .collect(),
        ))
    }
}
