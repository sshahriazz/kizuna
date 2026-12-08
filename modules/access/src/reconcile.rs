//! Reconcile and rebuild (docs/03 §5.3 step 7, §10.3): Postgres is the
//! truth, SpiceDB a projection. Per aggregate, compare what the tables say
//! with what SpiceDB has and repair the difference: write what's missing
//! or ends at another time, delete what nothing in Postgres says.
//!
//! - Only relationships whose truth it can read are compared: access's own
//!   (`role#member`; a workspace's grants, bans, timeouts and newcomers
//!   awaiting its rules; a channel's
//!   viewers, posters, managers and mutes), and those a [`FactSource`]
//!   provides (directory's owners and members, conversation's channels,
//!   threads and DM participants, from 4.1). Anything else is left alone.
//! - Threads are read through their parents: one read of every
//!   `channel#parent` naming a parent the source lists (by subject), not
//!   one per thread. A thread's other relationships aren't read (it has
//!   none; who may see it is asked of its parent), and a `parent` naming a
//!   channel no aggregate lists isn't found (it grants nothing).
//! - An aggregate with changes the relay hasn't applied is skipped (the
//!   relay is about to change it). While one is compared, its head row is
//!   locked, so no change there commits in between and a repair can never
//!   undo a newer change.
//! - Ended shares and sanctions aren't compared: SpiceDB hides them.
//! - The rebuild loads the schema and reconciles everything, waiting for
//!   the relay where it must: a new, empty SpiceDB comes out complete.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kizuna_contract_authz::spicedb::{RelationshipFilter, SubjectFilter};
use kizuna_contract_authz::tuple::{self, Subject, Tuple};
use kizuna_contract_authz::{Capability, Rule};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::spicedb::Sink as _;
use crate::{Access, Error, metrics, now_ms};

/// Another module's relationships, read from its tables.
pub trait FactSource: Send + Sync {
    /// The `(resource type, relation)` pairs it is the truth for.
    fn relations(&self) -> &[(&'static str, &'static str)];
    /// Its relationships in `aggregate` (a workspace, or a DM channel), and
    /// that aggregate's channels.
    fn facts(&self, aggregate: Uuid) -> BoxFuture<'_, Result<Facts, String>>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub tuples: Vec<Tuple>,
    pub channels: Vec<Uuid>,
    /// Channels whose threads' `parent` relationships are read through
    /// them: one read per parent (by subject), however many threads.
    pub parents: Vec<Uuid>,
}

/// Until directory and conversation exist (4.1, 5.1): no other facts, so
/// their relationships aren't compared.
pub struct NoFacts;

impl FactSource for NoFacts {
    fn relations(&self) -> &[(&'static str, &'static str)] {
        &[]
    }
    fn facts(&self, _: Uuid) -> BoxFuture<'_, Result<Facts, String>> {
        Box::pin(async { Ok(Facts::default()) })
    }
}

/// What a reconcile found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    /// Aggregates compared.
    pub compared: usize,
    /// Skipped: changes on their way through the relay.
    pub busy: usize,
    /// Relationships Postgres says SpiceDB should have.
    pub expected: usize,
    /// Written: missing, or ending at another time.
    pub touched: usize,
    /// Deleted: nothing in Postgres says them.
    pub deleted: usize,
}

impl Report {
    #[must_use]
    pub fn fixed(&self) -> usize {
        self.touched + self.deleted
    }
}

/// Whether access keeps `relation` on `resource_type` itself.
fn owned(resource_type: &str, relation: &str) -> bool {
    match resource_type {
        tuple::WORKSPACE => {
            matches!(relation, "banned" | "timed_out" | "awaiting_rules")
                || relation
                    .strip_suffix("_grant")
                    .and_then(Capability::from_name)
                    .is_some()
        }
        tuple::ROLE => relation == "member",
        tuple::CHANNEL => matches!(relation, "viewer" | "poster" | "manager" | "muted"),
        _ => false,
    }
}

fn subject(kind: i16, id: Uuid) -> Subject {
    if kind == 0 {
        Subject::Role(id.to_string())
    } else {
        Subject::User(id.to_string())
    }
}

/// What access's tables say for `aggregate`, and the roles and channels
/// to read from SpiceDB.
async fn expected(
    conn: &mut PgConnection,
    aggregate: Uuid,
) -> Result<(Vec<Tuple>, Vec<Uuid>, Vec<Uuid>), Error> {
    let ws = aggregate.to_string();
    let mut out = Vec::new();
    let roles = sqlx::query!(
        "SELECT id, is_base FROM access.roles WHERE workspace_id = $1",
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in &roles {
        if r.is_base {
            out.push(tuple::base_role(&r.id.to_string(), &ws));
        }
    }
    for m in sqlx::query!(
        r#"SELECT principal_id, role_id, (extract(epoch FROM until) * 1000)::bigint AS until_ms
           FROM access.member_roles
           WHERE workspace_id = $1 AND (until IS NULL OR until > now())"#,
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        out.push(
            tuple::role_member(&m.role_id.to_string(), &m.principal_id.to_string())
                .until(m.until_ms),
        );
    }
    for g in sqlx::query!(
        r#"SELECT capability, subject_kind, subject_id,
                  (extract(epoch FROM until) * 1000)::bigint AS until_ms
           FROM access.workspace_grants
           WHERE workspace_id = $1 AND (until IS NULL OR until > now())"#,
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        if let Some(cap) = Capability::from_name(&g.capability) {
            out.push(
                tuple::grant(&ws, cap, &subject(g.subject_kind, g.subject_id)).until(g.until_ms),
            );
        }
    }
    let mut channels = Vec::new();
    for a in sqlx::query!(
        r#"SELECT channel_id, rule, subject_kind, subject_id,
                  (extract(epoch FROM until) * 1000)::bigint AS until_ms
           FROM access.channel_access
           WHERE workspace_id = $1 AND (until IS NULL OR until > now())"#,
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        if let Some(rule) = Rule::from_name(&a.rule) {
            out.push(
                tuple::access(
                    &a.channel_id.to_string(),
                    rule,
                    &subject(a.subject_kind, a.subject_id),
                )
                .until(a.until_ms),
            );
        }
        channels.push(a.channel_id);
    }
    for b in sqlx::query_scalar!(
        "SELECT principal_id FROM access.bans WHERE workspace_id = $1 AND during @> now()",
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        out.push(tuple::banned(&ws, &b.to_string()));
    }
    for t in sqlx::query!(
        r#"SELECT principal_id, (extract(epoch FROM upper(during)) * 1000)::bigint AS "until_ms!"
           FROM access.timeouts WHERE workspace_id = $1 AND during @> now()"#,
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        out.push(tuple::timed_out(
            &ws,
            &t.principal_id.to_string(),
            t.until_ms,
        ));
    }
    for p in sqlx::query_scalar!(
        "SELECT principal_id FROM access.rules_agreements
         WHERE workspace_id = $1 AND agreed_at IS NULL",
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        out.push(tuple::awaiting_rules(&ws, &p.to_string()));
    }
    for m in sqlx::query!(
        r#"SELECT channel_id, principal_id,
                  (extract(epoch FROM upper(during)) * 1000)::bigint AS "until_ms!"
           FROM access.channel_mutes WHERE workspace_id = $1 AND during @> now()"#,
        aggregate
    )
    .fetch_all(&mut *conn)
    .await?
    {
        out.push(tuple::muted(
            &m.channel_id.to_string(),
            &m.principal_id.to_string(),
            m.until_ms,
        ));
        channels.push(m.channel_id);
    }
    Ok((out, roles.iter().map(|r| r.id).collect(), channels))
}

fn filter(resource_type: &str, id: Uuid) -> RelationshipFilter {
    RelationshipFilter {
        resource_type: resource_type.to_owned(),
        optional_resource_id: id.to_string(),
        ..Default::default()
    }
}

/// Every `channel:*#parent@channel:{parent}`: the threads under `parent`.
fn threads_of(parent: Uuid) -> RelationshipFilter {
    RelationshipFilter {
        resource_type: tuple::CHANNEL.to_owned(),
        optional_relation: "parent".to_owned(),
        optional_subject_filter: Some(SubjectFilter {
            subject_type: tuple::CHANNEL.to_owned(),
            optional_subject_id: parent.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl Access {
    /// Compares every aggregate and repairs SpiceDB where it differs.
    ///
    /// # Errors
    /// Postgres, SpiceDB or the fact source failed; aggregates already
    /// repaired stay repaired.
    pub async fn reconcile(&self, facts: &dyn FactSource) -> Result<Report, Error> {
        let aggregates = sqlx::query_scalar!(
            "SELECT aggregate_id FROM access.authz_heads ORDER BY aggregate_id"
        )
        .fetch_all(&self.pool)
        .await?;
        let mut report = Report::default();
        for aggregate in aggregates {
            self.reconcile_one(aggregate, facts, &mut report).await?;
        }
        sqlx::query!(
            "UPDATE access.authz_sync_state
             SET last_reconcile_at = now(), last_reconcile_fixed = $1, updated_at = now()",
            i32::try_from(report.fixed()).unwrap_or(i32::MAX)
        )
        .execute(&self.pool)
        .await?;
        metrics::fixed("touch", report.touched as u64);
        metrics::fixed("delete", report.deleted as u64);
        Ok(report)
    }

    async fn reconcile_one(
        &self,
        aggregate: Uuid,
        facts: &dyn FactSource,
        report: &mut Report,
    ) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        let head = sqlx::query!(
            "SELECT applied_seq, last_seq FROM access.authz_heads WHERE aggregate_id = $1 FOR UPDATE",
            aggregate
        )
        .fetch_one(&mut *tx)
        .await?;
        if head.applied_seq < head.last_seq {
            report.busy += 1;
            return Ok(());
        }
        let (mut want, roles, mut channels) = expected(&mut tx, aggregate).await?;
        let theirs = facts.facts(aggregate).await.map_err(Error::Unavailable)?;
        let managed = |t: &Tuple| {
            owned(t.resource_type, &t.relation)
                || facts
                    .relations()
                    .contains(&(t.resource_type, t.relation.as_str()))
        };
        want.extend(theirs.tuples.into_iter().filter(|t| managed(t)));
        channels.extend(theirs.channels);
        channels.push(aggregate); // a DM's own relationships
        channels.sort_unstable();
        channels.dedup();
        let mut parents = theirs.parents;
        parents.sort_unstable();
        parents.dedup();
        let now = now_ms();
        want.retain(|t| t.expires_at_ms.is_none_or(|end| end > now));

        let mut have = Vec::new();
        let mut filters = vec![filter(tuple::WORKSPACE, aggregate)];
        filters.extend(roles.iter().map(|r| filter(tuple::ROLE, *r)));
        filters.extend(channels.iter().map(|c| filter(tuple::CHANNEL, *c)));
        filters.extend(parents.iter().map(|p| threads_of(*p)));
        for f in filters {
            have.extend(
                self.spicedb
                    .read(f)
                    .await
                    .map_err(Error::Unavailable)?
                    .into_iter()
                    .filter(|t| managed(t)),
            );
        }

        let have: HashMap<_, &Tuple> = have.iter().map(|t| (t.key(), t)).collect();
        let want_keys: HashMap<_, &Tuple> = want.iter().map(|t| (t.key(), t)).collect();
        let mut updates = Vec::new();
        for t in &want {
            match have.get(&t.key()) {
                Some(h) if h.expires_at_ms == t.expires_at_ms => {}
                _ => {
                    tracing::info!(relationship = %t, "reconcile: writing what SpiceDB lacks");
                    updates.push(t.touch());
                    report.touched += 1;
                }
            }
        }
        for (key, t) in &have {
            if !want_keys.contains_key(key) {
                tracing::info!(relationship = %t, "reconcile: deleting what Postgres doesn't say");
                updates.push(t.delete());
                report.deleted += 1;
            }
        }
        report.compared += 1;
        report.expected += want.len();
        if !updates.is_empty() {
            let mut token = None;
            for chunk in updates.chunks(1_000) {
                token = Some(
                    self.spicedb
                        .write(chunk.to_vec())
                        .await
                        .map_err(Error::Unavailable)?,
                );
            }
            sqlx::query!(
                "UPDATE access.authz_heads SET zedtoken = $2, updated_at = now() WHERE aggregate_id = $1",
                aggregate,
                token
            )
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            self.live.applied(aggregate, head.applied_seq, token);
        }
        Ok(())
    }

    /// Loads the schema and makes SpiceDB match Postgres everywhere (a new
    /// or lost SpiceDB). Waits up to `wait` for the relay where changes are
    /// on their way.
    ///
    /// # Errors
    /// As [`Access::reconcile`]; [`Error::Unavailable`] if some aggregate
    /// stayed busy for `wait`.
    pub async fn rebuild(&self, facts: &dyn FactSource, wait: Duration) -> Result<Report, Error> {
        sqlx::query!(
            "UPDATE access.authz_sync_state
             SET rebuild_started_at = now(), rebuild_finished_at = NULL, updated_at = now()"
        )
        .execute(&self.pool)
        .await?;
        self.spicedb
            .write_schema()
            .await
            .map_err(Error::Unavailable)?;
        let deadline = tokio::time::Instant::now() + wait;
        let mut total = Report::default();
        loop {
            let r = self.reconcile(facts).await?;
            // The last pass compared everything; repairs add up over passes.
            total.compared = r.compared;
            total.expected = r.expected;
            total.touched += r.touched;
            total.deleted += r.deleted;
            total.busy = r.busy;
            if r.busy == 0 {
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(Error::Unavailable(format!(
                    "{} aggregate(s) still have changes on their way; is the relay running?",
                    r.busy
                )));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        sqlx::query!(
            "UPDATE access.authz_sync_state SET rebuild_finished_at = now(), updated_at = now()"
        )
        .execute(&self.pool)
        .await?;
        Ok(total)
    }
}

/// The reconcile on a schedule (`authz.reconcile`): at start, then every
/// `every`; sooner again after a failure.
pub struct Reconciler {
    access: Access,
    facts: std::sync::Arc<dyn FactSource>,
    every: Duration,
}

impl Reconciler {
    #[must_use]
    pub fn new(access: Access, facts: std::sync::Arc<dyn FactSource>, every: Duration) -> Self {
        Self {
            access,
            facts,
            every,
        }
    }
}

impl kizuna_kernel::LongLived for Reconciler {
    async fn step(&mut self) -> kizuna_kernel::Pace {
        match self.access.reconcile(self.facts.as_ref()).await {
            Ok(r) => {
                if r.fixed() > 0 {
                    tracing::warn!(
                        touched = r.touched,
                        deleted = r.deleted,
                        "reconcile repaired SpiceDB"
                    );
                } else {
                    tracing::info!(
                        compared = r.compared,
                        busy = r.busy,
                        "reconcile: SpiceDB matches Postgres"
                    );
                }
                kizuna_kernel::Pace::After(self.every)
            }
            Err(e) => {
                tracing::warn!(error = %e, "reconcile failed; trying again in 5 minutes");
                kizuna_kernel::Pace::After(Duration::from_secs(300).min(self.every))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_access_s_own_relations_are_compared() {
        assert!(owned("workspace", "ban_members_grant"));
        assert!(owned("workspace", "timed_out"));
        assert!(owned("workspace", "awaiting_rules"));
        assert!(owned("role", "member"));
        assert!(owned("channel", "muted"));
        assert!(!owned("workspace", "member"), "directory's");
        assert!(!owned("workspace", "owner"), "directory's");
        assert!(!owned("channel", "participant"), "conversation's");
        assert!(!owned("workspace", "frobnicate_grant"));
    }
}
