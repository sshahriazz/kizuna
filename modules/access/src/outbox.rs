//! The authz outbox (docs/03 §5.3, ADR 028): every relationship change is
//! written in the same transaction as the row it mirrors, numbered per
//! aggregate, and the relay ([`crate::relay`]) sends it to SpiceDB.

use kizuna_contract_authz::tuple::{self, Tuple};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::Error;
use crate::live::{Pending, Scope};

/// Add or remove one relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    /// Write it (or move when it ends).
    Touch,
    Delete,
}

impl Op {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Touch => "touch",
            Self::Delete => "delete",
        }
    }

    /// As stored.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "touch" => Some(Self::Touch),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

/// One relationship change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub op: Op,
    pub tuple: Tuple,
}

impl Change {
    #[must_use]
    pub fn touch(tuple: Tuple) -> Self {
        Self {
            op: Op::Touch,
            tuple,
        }
    }

    #[must_use]
    pub fn delete(tuple: Tuple) -> Self {
        Self {
            op: Op::Delete,
            tuple,
        }
    }

    /// Who loses something by it, if anyone: a removal, a sanction, or a
    /// share given an end (which may be sooner than before). Everyone there
    /// when it's not about one person.
    fn revokes(&self) -> Option<Scope> {
        let t = &self.tuple;
        let takes = match self.op {
            Op::Delete => true,
            Op::Touch => {
                matches!(
                    t.relation.as_str(),
                    "banned" | "timed_out" | "muted" | "awaiting_rules"
                ) || t.expires_at_ms.is_some()
            }
        };
        if !takes {
            return None;
        }
        Some(match (t.subject_type, t.subject_relation) {
            (tuple::USER, None) => t
                .subject_id
                .parse()
                .map_or(Scope::Everyone, Scope::Principal),
            _ => Scope::Everyone,
        })
    }
}

fn id(text: &str) -> Result<Uuid, Error> {
    text.parse()
        .map_err(|_| Error::Invalid(format!("not a uuid: {text}")))
}

/// Writes `changes` to the outbox as `aggregate`'s next change, inside the
/// caller's transaction. After it commits, pass the result to
/// [`crate::Access::committed`] (revocations apply at once, the relay
/// wakes); if it doesn't commit, nothing happened.
///
/// The aggregate is the workspace, or the channel for DMs and group DMs.
/// Bumping its head locks it until commit, so changes are numbered in
/// commit order with no gaps. No changes: nothing is written (a number
/// with no rows would never be applied, and the aggregate would wait for
/// the relay for good); the result's `seq` is 0.
///
/// # Errors
/// An id isn't a uuid, or the database failed.
pub async fn record(
    conn: &mut PgConnection,
    aggregate: Uuid,
    changes: &[Change],
) -> Result<Pending, Error> {
    if changes.is_empty() {
        return Ok(Pending {
            aggregate,
            seq: 0,
            revokes: Vec::new(),
        });
    }
    let seq = sqlx::query_scalar!(
        "INSERT INTO access.authz_heads (aggregate_id, last_seq) VALUES ($1, 1)
         ON CONFLICT (aggregate_id) DO UPDATE
           SET last_seq = access.authz_heads.last_seq + 1, updated_at = now()
         RETURNING last_seq",
        aggregate
    )
    .fetch_one(&mut *conn)
    .await?;
    let n = changes.len();
    let (mut rtype, mut rid, mut rel) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let (mut stype, mut sid, mut srel) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let (mut ops, mut ends) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for c in changes {
        let t = &c.tuple;
        rtype.push(t.resource_type.to_owned());
        rid.push(id(&t.resource_id)?);
        rel.push(t.relation.clone());
        stype.push(t.subject_type.to_owned());
        sid.push(id(&t.subject_id)?);
        srel.push(t.subject_relation.map(str::to_owned));
        ops.push(c.op.as_str().to_owned());
        ends.push(t.expires_at_ms);
    }
    sqlx::query!(
        "INSERT INTO access.authz_outbox
           (aggregate_id, aggregate_seq, resource_type, resource_id, relation,
            subject_type, subject_id, subject_relation, op, expires_at)
         SELECT $1, $2, rt, ri, re, st, si, sr, o,
                CASE WHEN e IS NULL THEN NULL ELSE to_timestamp(e / 1000.0) END
         FROM UNNEST($3::text[], $4::uuid[], $5::text[], $6::text[], $7::uuid[],
                     $8::text[], $9::text[], $10::bigint[])
           AS u(rt, ri, re, st, si, sr, o, e)",
        aggregate,
        seq,
        &rtype,
        &rid,
        &rel,
        &stype,
        &sid,
        &srel as &[Option<String>],
        &ops,
        &ends as &[Option<i64>],
    )
    .execute(&mut *conn)
    .await?;
    let mut revokes: Vec<Scope> = Vec::new();
    for scope in changes.iter().filter_map(Change::revokes) {
        if !revokes.contains(&scope) {
            revokes.push(scope);
        }
    }
    Ok(Pending {
        aggregate,
        seq,
        revokes,
    })
}

#[cfg(test)]
mod tests {
    use kizuna_contract_authz::tuple::Subject;
    use kizuna_contract_authz::{Capability, Rule};

    use super::*;

    #[test]
    fn removals_sanctions_and_ends_revoke() {
        let (ws, ch, lina, role) = (
            Uuid::now_v7().to_string(),
            Uuid::now_v7().to_string(),
            Uuid::now_v7(),
            Uuid::now_v7().to_string(),
        );
        let lina_s = lina.to_string();
        let person = Subject::User(lina_s.clone());
        let group = Subject::Role(role.clone());
        let cases = [
            (
                Change::touch(tuple::grant(&ws, Capability::BanMembers, &person)),
                None,
            ),
            (
                Change::delete(tuple::grant(&ws, Capability::BanMembers, &person)),
                Some(Scope::Principal(lina)),
            ),
            (
                Change::delete(tuple::access(&ch, Rule::Viewer, &group)),
                Some(Scope::Everyone),
            ),
            (
                Change::touch(tuple::banned(&ws, &lina_s)),
                Some(Scope::Principal(lina)),
            ),
            (
                Change::touch(tuple::muted(&ch, &lina_s, 1)),
                Some(Scope::Principal(lina)),
            ),
            (
                Change::touch(tuple::access(&ch, Rule::Poster, &group).until(Some(1))),
                Some(Scope::Everyone),
            ),
            (
                Change::delete(tuple::base_role(&role, &ws)),
                Some(Scope::Everyone),
            ),
            (Change::touch(tuple::role_member(&role, &lina_s)), None),
        ];
        for (change, expected) in cases {
            assert_eq!(change.revokes(), expected, "{}", change.tuple);
        }
    }
}
