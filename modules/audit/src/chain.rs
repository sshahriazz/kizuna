//! The hash chains (docs/03 §5.10): appending an event to its stream's
//! chain, and verifying every chain again.
//!
//! An event's hash is SHA-256 of the previous hash and the event's
//! canonical bytes: each hashed field in a fixed order, length-prefixed
//! (u32, big-endian; `u32::MAX` for none). The time is its microseconds
//! and the details JSON as Postgres writes `jsonb` back, so what is read
//! is what was hashed. Not hashed: the IP address (scrubbed after 90
//! days) and the user agent.

use ring::digest::{Context, SHA256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Error, NewEvent, Recorded, stream_of};

/// The hash a chain starts from.
pub const GENESIS: [u8; 32] = [0; 32];

/// An event's hashed fields, as written or as read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hashed<'a> {
    pub id: Uuid,
    pub occurred_micros: i64,
    pub stream: i16,
    pub chain_seq: i64,
    pub actor: Option<Uuid>,
    pub actor_kind: &'a str,
    pub on_behalf_of: Option<Uuid>,
    pub grant: Option<Uuid>,
    pub workspace: Option<Uuid>,
    pub action: &'a str,
    pub target_kind: Option<&'a str>,
    pub target: Option<Uuid>,
    pub outcome: i16,
    pub source: &'a str,
    pub external_id: Option<&'a str>,
    pub count: i32,
    pub details: &'a str,
}

fn put(out: &mut Vec<u8>, field: Option<&[u8]>) {
    match field {
        Some(bytes) => {
            let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX - 1);
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(bytes);
        }
        None => out.extend_from_slice(&u32::MAX.to_be_bytes()),
    }
}

impl Hashed<'_> {
    /// The canonical bytes.
    #[must_use]
    pub fn canonical(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(256 + self.details.len());
        let id = |u: Option<Uuid>| u.map(|u| u.as_bytes().to_vec());
        put(&mut out, Some(self.id.as_bytes()));
        put(&mut out, Some(&self.occurred_micros.to_be_bytes()));
        put(&mut out, Some(&self.stream.to_be_bytes()));
        put(&mut out, Some(&self.chain_seq.to_be_bytes()));
        put(&mut out, id(self.actor).as_deref());
        put(&mut out, Some(self.actor_kind.as_bytes()));
        put(&mut out, id(self.on_behalf_of).as_deref());
        put(&mut out, id(self.grant).as_deref());
        put(&mut out, id(self.workspace).as_deref());
        put(&mut out, Some(self.action.as_bytes()));
        put(&mut out, self.target_kind.map(str::as_bytes));
        put(&mut out, id(self.target).as_deref());
        put(&mut out, Some(&self.outcome.to_be_bytes()));
        put(&mut out, Some(self.source.as_bytes()));
        put(&mut out, self.external_id.map(str::as_bytes));
        put(&mut out, Some(&self.count.to_be_bytes()));
        put(&mut out, Some(self.details.as_bytes()));
        out
    }

    /// Its hash after `prev`.
    #[must_use]
    pub fn hash(&self, prev: &[u8]) -> [u8; 32] {
        let mut ctx = Context::new(&SHA256);
        ctx.update(prev);
        ctx.update(&self.canonical());
        let mut out = [0u8; 32];
        out.copy_from_slice(ctx.finish().as_ref());
        out
    }
}

/// Appends `event` to its chain in the caller's transaction.
pub(crate) async fn append(
    conn: &mut PgConnection,
    event: &NewEvent<'_>,
) -> Result<Option<Recorded>, Error> {
    if event.count < 1 {
        return Err(Error::Invalid("an audit event counts at least 1"));
    }
    if !event.details.trim_start().starts_with('{') {
        return Err(Error::Invalid("audit details must be a JSON object"));
    }
    let stream = stream_of(event.actor);
    // The head first: the chain's next place, and what this event will
    // read back as (the time and details as Postgres keeps them).
    let head = sqlx::query!(
        r#"SELECT h.last_seq, h.last_hash,
                  $2::text::jsonb::text AS "details!",
                  (extract(epoch FROM COALESCE($3::text::timestamptz, now())) * 1000000)::bigint AS "micros!"
           FROM audit.chain_heads h WHERE h.stream = $1 FOR UPDATE"#,
        stream,
        event.details,
        event.occurred_at
    )
    .fetch_one(&mut *conn)
    .await?;
    if let Some(external) = event.external_id {
        // After the lock: one written meanwhile by another node is seen.
        let seen = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM audit.events WHERE external_id = $1) AS "seen!""#,
            external
        )
        .fetch_one(&mut *conn)
        .await?;
        if seen {
            return Ok(None);
        }
    }
    let id = Uuid::now_v7();
    let chain_seq = head.last_seq + 1;
    let hashed = Hashed {
        id,
        occurred_micros: head.micros,
        stream,
        chain_seq,
        actor: event.actor,
        actor_kind: event.actor_kind.as_str(),
        on_behalf_of: None,
        grant: None,
        workspace: event.workspace,
        action: event.action,
        target_kind: event.target.map(|(k, _)| k),
        target: event.target.map(|(_, t)| t),
        outcome: event.outcome as i16,
        source: event.source.as_str(),
        external_id: event.external_id,
        count: event.count,
        details: &head.details,
    };
    let hash = hashed.hash(&head.last_hash);
    sqlx::query!(
        "WITH written AS (
           INSERT INTO audit.events
             (id, occurred_at, stream, chain_seq, actor_id, actor_kind, workspace_id, action,
              target_kind, target_id, outcome, source, external_id, count, ip, user_agent,
              details, prev_hash, hash)
           VALUES ($1, COALESCE($2::text::timestamptz, now()), $3, $4, $5, $6, $7, $8, $9, $10, $11,
                   $12, $13, $14, $15::text::inet, $16, $17::text::jsonb, $18, $19)
         )
         UPDATE audit.chain_heads SET last_seq = $4, last_hash = $19 WHERE stream = $3",
        id,
        event.occurred_at,
        stream,
        chain_seq,
        event.actor,
        hashed.actor_kind,
        event.workspace,
        event.action,
        hashed.target_kind,
        hashed.target,
        hashed.outcome,
        hashed.source,
        event.external_id,
        event.count,
        event.ip.map(|ip| ip.to_string()),
        event.user_agent,
        event.details,
        &head.last_hash,
        &hash[..],
    )
    .execute(&mut *conn)
    .await?;
    Ok(Some(Recorded {
        id,
        occurred_at_ms: head.micros / 1000,
        stream,
        chain_seq,
    }))
}

/// A chain that holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verified {
    pub stream: i16,
    pub events: i64,
}

/// Where a chain breaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    pub stream: i16,
    /// The first place that doesn't hold (0: the head itself).
    pub chain_seq: i64,
    pub why: &'static str,
}

/// Rows read per batch while verifying.
const BATCH: i64 = 1_000;

impl crate::Audit {
    /// Reads `stream`'s chain in order and hashes it again.
    ///
    /// # Errors
    /// `Db` when the database fails; a chain that doesn't hold is `Ok(Err)`.
    pub async fn verify(&self, stream: i16) -> Result<Result<Verified, Broken>, Error> {
        let head = sqlx::query!(
            "SELECT last_seq, last_hash FROM audit.chain_heads WHERE stream = $1",
            stream
        )
        .fetch_one(&self.pool)
        .await?;
        let broken = |chain_seq, why| {
            Ok(Err(Broken {
                stream,
                chain_seq,
                why,
            }))
        };
        let mut prev = GENESIS.to_vec();
        let mut at = 0i64;
        loop {
            let rows = sqlx::query!(
                r#"SELECT id, (extract(epoch FROM occurred_at) * 1000000)::bigint AS "micros!",
                          chain_seq, actor_id, actor_kind, on_behalf_of, grant_id, workspace_id,
                          action, target_kind, target_id, outcome, source, external_id, count,
                          details::text AS "details!", prev_hash, hash
                   FROM audit.events WHERE stream = $1 AND chain_seq > $2
                   ORDER BY chain_seq LIMIT $3"#,
                stream,
                at,
                BATCH
            )
            .fetch_all(&self.pool)
            .await?;
            let n = rows.len();
            for r in rows {
                if r.chain_seq != at + 1 {
                    return broken(at + 1, "an event is missing");
                }
                if r.prev_hash != prev {
                    return broken(r.chain_seq, "it doesn't follow the event before");
                }
                let hashed = Hashed {
                    id: r.id,
                    occurred_micros: r.micros,
                    stream,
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
                if hashed.hash(&prev)[..] != r.hash[..] {
                    return broken(r.chain_seq, "it was changed after it was written");
                }
                prev = r.hash;
                at = r.chain_seq;
            }
            if n < usize::try_from(BATCH).unwrap_or(usize::MAX) {
                break;
            }
        }
        if at != head.last_seq || prev != head.last_hash {
            return broken(0, "the chain's head doesn't match its last event");
        }
        Ok(Ok(Verified { stream, events: at }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Hashed<'static> {
        Hashed {
            id: Uuid::from_u128(1),
            occurred_micros: 1_700_000_000_000_000,
            stream: 3,
            chain_seq: 1,
            actor: Some(Uuid::from_u128(2)),
            actor_kind: "human",
            on_behalf_of: None,
            grant: None,
            workspace: None,
            action: "auth.signed_in",
            target_kind: None,
            target: None,
            outcome: 0,
            source: "kizuna",
            external_id: None,
            count: 1,
            details: "{}",
        }
    }

    #[test]
    fn every_field_counts_and_none_differs_from_empty() {
        let a = sample();
        let h = a.hash(&GENESIS);
        let mut b = sample();
        b.count = 2;
        assert_ne!(b.hash(&GENESIS), h);
        let mut c = sample();
        c.target_kind = Some("");
        assert_ne!(c.hash(&GENESIS), h, "none and empty differ");
        let mut d = sample();
        d.details = "{\"a\": 1}";
        assert_ne!(d.hash(&GENESIS), h);
        assert_ne!(a.hash(&[1; 32]), h, "the previous hash counts");
        // Fields can't be shifted into each other.
        let mut e = sample();
        e.action = "auth.signed_inhuman";
        e.actor_kind = "";
        assert_ne!(e.hash(&GENESIS), h);
    }
}
