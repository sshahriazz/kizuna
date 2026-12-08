//! Reading a workspace's log (slice 10.5): what its admins and
//! moderators did, newest first, a page at a time, by actor, action and
//! time, each entry checked against its hash chain as it is read.
//!
//! - **Pages** follow `audit_by_ws (workspace_id, occurred_at DESC)`:
//!   ordered by the time and then the id, and cut after the last entry of
//!   the page before, found by its id (the cursor's millisecond bounds the
//!   lookup to one partition). Entries in one millisecond are neither
//!   skipped nor repeated.
//! - **Verified:** each entry's fields are hashed again after its
//!   `prev_hash`, which must be the stored hash of the entry before it in
//!   its chain (the zero hash for a chain's first). A row changed after it
//!   was written, or one before it changed or removed, reads unverified.
//!   That is one primary-key probe per entry, not a walk of the chain:
//!   `kizuna audit verify` still walks every chain.
//! - **Live** ([`Audit::workspace_entries_between`]): what was written
//!   since the chains' heads were last read, for the sessions with a
//!   workspace's log open (follow-up 10.5). A chain is written one entry
//!   at a time under its head's lock, so its places commit in order:
//!   reading up to the head misses nothing and repeats nothing.

use uuid::Uuid;

use crate::chain::{GENESIS, Hashed};
use crate::{Audit, Cursor, Error};

/// What to read.
#[derive(Debug, Clone, Default)]
pub struct Filter<'a> {
    /// Only this person's.
    pub actor: Option<Uuid>,
    /// Only these actions (the caller passes the whole closed list for
    /// "all").
    pub actions: &'a [&'a str],
    /// From this time on (inclusive).
    pub since_ms: Option<i64>,
    /// Before this time.
    pub until_ms: Option<i64>,
}

/// A workspace's entry as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: Uuid,
    /// Whose log it is in.
    pub workspace: Option<Uuid>,
    pub occurred_at_ms: i64,
    pub actor: Option<Uuid>,
    pub action: String,
    pub target_kind: Option<String>,
    pub target: Option<Uuid>,
    /// The JSON object it keeps (label, changes, reason).
    pub details: String,
    /// Its hash checks out and it follows the entry before it.
    pub verified: bool,
}

/// A row as the workspace reads select it, with the hash of the entry
/// before it in its chain.
struct Raw {
    id: Uuid,
    ms: i64,
    micros: i64,
    stream: i16,
    chain_seq: i64,
    actor_id: Option<Uuid>,
    actor_kind: String,
    on_behalf_of: Option<Uuid>,
    grant_id: Option<Uuid>,
    workspace_id: Option<Uuid>,
    action: String,
    target_kind: Option<String>,
    target_id: Option<Uuid>,
    outcome: i16,
    source: String,
    external_id: Option<String>,
    count: i32,
    details: String,
    prev_hash: Vec<u8>,
    hash: Vec<u8>,
    before_hash: Option<Vec<u8>>,
}

/// `r` as an entry, checked against its chain.
fn entry(r: Raw) -> Entry {
    let hashed = Hashed {
        id: r.id,
        occurred_micros: r.micros,
        stream: r.stream,
        chain_seq: r.chain_seq,
        actor: r.actor_id,
        actor_kind: &r.actor_kind,
        on_behalf_of: r.on_behalf_of,
        grant: r.grant_id,
        workspace: r.workspace_id,
        action: &r.action,
        target_kind: r.target_kind.as_deref(),
        target: r.target_id,
        outcome: r.outcome,
        source: &r.source,
        external_id: r.external_id.as_deref(),
        count: r.count,
        details: &r.details,
    };
    let follows = match &r.before_hash {
        Some(h) => *h == r.prev_hash,
        None => r.chain_seq == 1 && r.prev_hash[..] == GENESIS[..],
    };
    let verified = follows && hashed.hash(&r.prev_hash)[..] == r.hash[..];
    Entry {
        id: r.id,
        workspace: r.workspace_id,
        occurred_at_ms: r.ms,
        actor: r.actor_id,
        action: r.action,
        target_kind: r.target_kind,
        target: r.target_id,
        details: r.details,
        verified,
    }
}

impl Audit {
    /// `workspace`'s entries matching `filter`, newest first: `limit` of
    /// them after `before` (the last of the page before), and how many
    /// match in all (counted up to `cap`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn workspace_events(
        &self,
        workspace: Uuid,
        filter: &Filter<'_>,
        before: Option<Cursor>,
        limit: i64,
        cap: i64,
    ) -> Result<(Vec<Entry>, i64), Error> {
        let actions: Vec<String> = filter.actions.iter().map(|a| (*a).to_owned()).collect();
        let (before_ms, before_id) =
            before.map_or((None, None), |c| (Some(c.occurred_at_ms), Some(c.id)));
        let rows = sqlx::query_as!(
            Raw,
            r#"SELECT e.id, floor(extract(epoch FROM e.occurred_at) * 1000)::bigint AS "ms!",
                      (extract(epoch FROM e.occurred_at) * 1000000)::bigint AS "micros!",
                      e.stream, e.chain_seq, e.actor_id, e.actor_kind, e.on_behalf_of, e.grant_id,
                      e.workspace_id, e.action, e.target_kind, e.target_id, e.outcome, e.source,
                      e.external_id, e.count, e.details::text AS "details!", e.prev_hash, e.hash,
                      (SELECT p.hash FROM audit.events p
                       WHERE p.stream = e.stream AND p.chain_seq = e.chain_seq - 1) AS before_hash
               FROM audit.events e
               WHERE e.workspace_id = $1 AND e.action = ANY($2)
                 AND ($3::uuid IS NULL OR e.actor_id = $3)
                 AND ($4::bigint IS NULL OR e.occurred_at >= to_timestamp($4 / 1000.0))
                 AND ($5::bigint IS NULL OR e.occurred_at < to_timestamp($5 / 1000.0))
                 AND ($6::bigint IS NULL OR (
                       e.occurred_at < to_timestamp(($6 + 1) / 1000.0)
                       AND (e.occurred_at, e.id) < (
                         SELECT c.occurred_at, c.id FROM audit.events c
                         WHERE c.id = $7 AND c.workspace_id = $1
                           AND c.occurred_at >= to_timestamp($6 / 1000.0)
                           AND c.occurred_at < to_timestamp(($6 + 1) / 1000.0))))
               ORDER BY e.occurred_at DESC, e.id DESC
               LIMIT $8"#,
            workspace,
            &actions,
            filter.actor,
            filter.since_ms,
            filter.until_ms,
            before_ms,
            before_id,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM (
                 SELECT 1 FROM audit.events
                 WHERE workspace_id = $1 AND action = ANY($2)
                   AND ($3::uuid IS NULL OR actor_id = $3)
                   AND ($4::bigint IS NULL OR occurred_at >= to_timestamp($4 / 1000.0))
                   AND ($5::bigint IS NULL OR occurred_at < to_timestamp($5 / 1000.0))
                 LIMIT $6) capped"#,
            workspace,
            &actions,
            filter.actor,
            filter.since_ms,
            filter.until_ms,
            cap
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((rows.into_iter().map(entry).collect(), total))
    }

    /// Each chain's last place now. Every place up to it is committed and
    /// none appears below it later (a chain is written under its head's
    /// lock, one entry at a time).
    ///
    /// # Errors
    /// The database failed.
    pub async fn chain_heads(&self) -> Result<Vec<(i16, i64)>, Error> {
        Ok(
            sqlx::query!("SELECT stream, last_seq FROM audit.chain_heads ORDER BY stream")
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .map(|r| (r.stream, r.last_seq))
                .collect(),
        )
    }

    /// The entries of `workspaces` written in each chain after `after` up
    /// to `upto` (both from [`Audit::chain_heads`]; a chain not in `after`
    /// is skipped), in chain order, at most `limit`, of the last hour
    /// only (so the partitions are pruned). For the live log (10.5).
    ///
    /// # Errors
    /// The database failed.
    pub async fn workspace_entries_between(
        &self,
        workspaces: &[Uuid],
        after: &[(i16, i64)],
        upto: &[(i16, i64)],
        limit: i64,
    ) -> Result<Vec<Entry>, Error> {
        let (mut streams, mut froms, mut tos) = (Vec::new(), Vec::new(), Vec::new());
        for (stream, to) in upto {
            if let Some((_, from)) = after.iter().find(|(s, _)| s == stream)
                && to > from
            {
                streams.push(*stream);
                froms.push(*from);
                tos.push(*to);
            }
        }
        if streams.is_empty() || workspaces.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as!(
            Raw,
            r#"SELECT e.id, floor(extract(epoch FROM e.occurred_at) * 1000)::bigint AS "ms!",
                      (extract(epoch FROM e.occurred_at) * 1000000)::bigint AS "micros!",
                      e.stream, e.chain_seq, e.actor_id, e.actor_kind, e.on_behalf_of, e.grant_id,
                      e.workspace_id, e.action, e.target_kind, e.target_id, e.outcome, e.source,
                      e.external_id, e.count, e.details::text AS "details!", e.prev_hash, e.hash,
                      (SELECT p.hash FROM audit.events p
                       WHERE p.stream = e.stream AND p.chain_seq = e.chain_seq - 1) AS before_hash
               FROM unnest($1::smallint[], $2::bigint[], $3::bigint[]) AS m(stream, after_seq, upto)
               JOIN audit.events e
                 ON e.stream = m.stream AND e.chain_seq > m.after_seq AND e.chain_seq <= m.upto
               WHERE e.workspace_id = ANY($4) AND e.occurred_at > now() - interval '1 hour'
               ORDER BY e.stream, e.chain_seq
               LIMIT $5"#,
            &streams,
            &froms,
            &tos,
            workspaces,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(entry).collect())
    }
}
