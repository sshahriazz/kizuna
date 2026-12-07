//! Notification preferences (docs/03 §5.6), slice 8.3: mute and unmute,
//! per channel, per workspace or everywhere. A muted conversation never
//! counts as unread. Levels, the DND schedule and the email digest join
//! the same rows with 13.3 and 13.4.

use uuid::Uuid;

use crate::{Error, ReadStates};

/// What a preference applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Global,
    Workspace(Uuid),
    Channel(Uuid),
}

impl Scope {
    pub(crate) fn to_db(self) -> (i16, Uuid) {
        match self {
            Self::Global => (0, Uuid::nil()),
            Self::Workspace(id) => (1, id),
            Self::Channel(id) => (2, id),
        }
    }

    pub(crate) fn from_db(kind: i16, id: Uuid) -> Option<Self> {
        match kind {
            0 => Some(Self::Global),
            1 => Some(Self::Workspace(id)),
            2 => Some(Self::Channel(id)),
            _ => None,
        }
    }
}

/// Whether something is muted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Muted {
    No,
    /// Until this time (Unix milliseconds).
    Until(i64),
    /// Until unmuted.
    Forever,
}

/// A preference in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pref {
    pub scope: Scope,
    pub muted: Muted,
}

impl ReadStates {
    /// Mutes `scope` for `principal` (or unmutes it with [`Muted::No`]).
    /// One upsert; idempotent.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_muted(
        &self,
        principal: Uuid,
        scope: Scope,
        muted: Muted,
    ) -> Result<Pref, Error> {
        let (kind, id) = scope.to_db();
        let (until_ms, forever) = match muted {
            Muted::No => (None, false),
            Muted::Until(ms) => (Some(ms), false),
            Muted::Forever => (None, true),
        };
        sqlx::query!(
            "INSERT INTO readstate.notification_prefs (principal_id, scope_kind, scope_id, muted_until)
             VALUES ($1, $2, $3,
                     CASE WHEN $5 THEN 'infinity'::timestamptz
                          WHEN $4::bigint IS NULL THEN NULL
                          ELSE to_timestamp($4 / 1000.0) END)
             ON CONFLICT (principal_id, scope_kind, scope_id) DO UPDATE
               SET muted_until = EXCLUDED.muted_until, updated_at = now()",
            principal,
            kind,
            id,
            until_ms,
            forever
        )
        .execute(&self.pool)
        .await?;
        Ok(Pref { scope, muted })
    }

    /// `principal`'s mutes in force now (an expired one is as none).
    ///
    /// # Errors
    /// The database failed.
    pub async fn mutes(&self, principal: Uuid) -> Result<Vec<Pref>, Error> {
        let rows = sqlx::query!(
            r#"SELECT scope_kind, scope_id, muted_until = 'infinity' AS "forever!",
                      CASE WHEN muted_until = 'infinity' THEN NULL
                           ELSE (extract(epoch FROM muted_until) * 1000)::bigint END AS until_ms
               FROM readstate.notification_prefs
               WHERE principal_id = $1 AND muted_until > now()"#,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                let scope = Scope::from_db(r.scope_kind, r.scope_id)?;
                let muted = if r.forever {
                    Muted::Forever
                } else {
                    Muted::Until(r.until_ms?)
                };
                Some(Pref { scope, muted })
            })
            .collect())
    }

    /// Which of `people` have `channel` muted now: the channel, its
    /// workspace (`workspace`; none for a DM) or everywhere. One read, for
    /// deciding alerts (13.2).
    ///
    /// # Errors
    /// The database failed.
    pub async fn muted_among(
        &self,
        people: &[Uuid],
        channel: Uuid,
        workspace: Option<Uuid>,
    ) -> Result<Vec<Uuid>, Error> {
        if people.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar!(
            "SELECT DISTINCT principal_id FROM readstate.notification_prefs
             WHERE principal_id = ANY($1) AND muted_until > now()
               AND (scope_kind = 0
                    OR (scope_kind = 1 AND scope_id = $3)
                    OR (scope_kind = 2 AND scope_id = $2))",
            people,
            channel,
            workspace
        )
        .fetch_all(&self.pool)
        .await?)
    }
}
