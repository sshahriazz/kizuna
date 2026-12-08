//! Notification levels and the do not disturb schedule (slice 13.3;
//! docs/03 §5.6), on the same rows as mute ([`crate::prefs`]).
//!
//! - **Levels** ([`Level`]) everywhere, per workspace or per channel: a
//!   channel's over its workspace's over the global one; none set:
//!   [`Level::Mentions`]. `NULL` is "use the default".
//! - **The schedule** ([`Schedule`]) on the global row, checked by the
//!   clock in the database (`readstate.dnd_at`, migration 0004), which has
//!   the time zone rules; a time zone is kept only if the database knows
//!   it.
//! - **The decision** ([`ReadStates::hush_among`]): for each of a
//!   message's candidates, their level for its channel, whether it is
//!   muted, whether their schedule is on now and lets urgent mentions
//!   through (13.3's urgent bypass: [`Hush::lets_urgent`]). One read.

use std::collections::HashMap;

use uuid::Uuid;

use crate::{Error, ReadStates, Scope};

/// What to be notified about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// Every new message.
    All,
    /// Mentions, replies and reactions to you, and direct messages.
    Mentions,
    /// Nothing.
    Nothing,
}

impl Level {
    /// With nothing set.
    pub const DEFAULT: Self = Self::Mentions;

    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mentions => "mentions",
            Self::Nothing => "none",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "all" => Some(Self::All),
            "mentions" => Some(Self::Mentions),
            "none" => Some(Self::Nothing),
            _ => None,
        }
    }
}

/// Do not disturb by the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub enabled: bool,
    /// Minutes after midnight.
    pub from: i32,
    pub to: i32,
    /// Bit 0 Monday ... bit 6 Sunday.
    pub days: i32,
    /// Let urgent mentions through.
    pub urgent: bool,
    /// An IANA time zone the database knows.
    pub timezone: String,
}

/// How one person takes a message's alert now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hush {
    pub level: Level,
    pub muted: bool,
    /// Inside their schedule now.
    pub dnd: bool,
    /// Their schedule lets urgent mentions through (urgent bypass).
    pub urgent: bool,
}

impl Hush {
    /// Nothing set.
    pub const DEFAULT: Self = Self {
        level: Level::DEFAULT,
        muted: false,
        dnd: false,
        urgent: false,
    };

    /// Whether an alert at `level` or below reaches them: not muted, not
    /// inside their schedule, and their level at least `wanted` (`All`
    /// passes everything, `Mentions` what is about them, `Nothing`
    /// nothing).
    #[must_use]
    pub fn lets(self, wanted: Level) -> bool {
        let level_ok = match (self.level, wanted) {
            (Level::Nothing, _) | (Level::Mentions, Level::All) => false,
            (Level::All | Level::Mentions, _) => true,
        };
        !self.muted && !self.dnd && level_ok
    }

    /// As [`Hush::lets`] for an urgent mention (a DM or group DM, or an
    /// `@here` / `@everyone` from someone who may manage the workspace):
    /// it also passes their schedule when it lets urgent mentions through.
    #[must_use]
    pub fn lets_urgent(self, wanted: Level) -> bool {
        Self {
            dnd: self.dnd && !self.urgent,
            ..self
        }
        .lets(wanted)
    }

    /// Whether an urgent mention reaches them only by the urgent bypass
    /// (it is marked so).
    #[must_use]
    pub fn breaks_through(self) -> bool {
        self.dnd && self.urgent
    }
}

impl ReadStates {
    /// Sets `principal`'s level for `scope`; `None` goes back to the
    /// default. One upsert; idempotent.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_level(
        &self,
        principal: Uuid,
        scope: Scope,
        level: Option<Level>,
    ) -> Result<(), Error> {
        let (kind, id) = scope.to_db();
        sqlx::query!(
            "INSERT INTO readstate.notification_prefs (principal_id, scope_kind, scope_id, level)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (principal_id, scope_kind, scope_id) DO UPDATE
               SET level = EXCLUDED.level, updated_at = now()",
            principal,
            kind,
            id,
            level.map(Level::as_str),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// `principal`'s levels set (not the defaults).
    ///
    /// # Errors
    /// The database failed.
    pub async fn levels(&self, principal: Uuid) -> Result<Vec<(Scope, Level)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT scope_kind, scope_id, level AS "level!"
               FROM readstate.notification_prefs
               WHERE principal_id = $1 AND level IS NOT NULL
               ORDER BY scope_kind, scope_id"#,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some((
                    Scope::from_db(r.scope_kind, r.scope_id)?,
                    Level::parse(&r.level)?,
                ))
            })
            .collect())
    }

    /// Keeps `principal`'s schedule and plans its next summary
    /// ([`crate::held`]); `false` (nothing kept) when the database doesn't
    /// know its time zone. One transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_schedule(&self, principal: Uuid, s: &Schedule) -> Result<bool, Error> {
        let mut tx = self.pool.begin().await?;
        let kept = sqlx::query!(
            "INSERT INTO readstate.notification_prefs (principal_id, scope_kind, scope_id, dnd_schedule)
             SELECT $1, 0, '00000000-0000-0000-0000-000000000000',
                    jsonb_build_object('enabled', $2::bool, 'from', $3::int, 'to', $4::int,
                                       'days', $5::int, 'urgent', $6::bool, 'timezone', $7::text)
             WHERE EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $7)
             ON CONFLICT (principal_id, scope_kind, scope_id) DO UPDATE
               SET dnd_schedule = EXCLUDED.dnd_schedule, updated_at = now()",
            principal,
            s.enabled,
            s.from,
            s.to,
            s.days,
            s.urgent,
            s.timezone,
        )
        .execute(&mut *tx)
        .await?;
        if kept.rows_affected() != 1 {
            return Ok(false);
        }
        sqlx::query!("SELECT readstate.dnd_plan($1, now())", principal)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// `principal`'s schedule, if one was ever kept.
    ///
    /// # Errors
    /// The database failed.
    pub async fn schedule(&self, principal: Uuid) -> Result<Option<Schedule>, Error> {
        let row = sqlx::query!(
            r#"SELECT (dnd_schedule ->> 'enabled')::bool AS "enabled!",
                      (dnd_schedule ->> 'from')::int AS "from!",
                      (dnd_schedule ->> 'to')::int AS "to!",
                      (dnd_schedule ->> 'days')::int AS "days!",
                      (dnd_schedule ->> 'urgent')::bool AS "urgent!",
                      dnd_schedule ->> 'timezone' AS "timezone!"
               FROM readstate.notification_prefs
               WHERE principal_id = $1 AND scope_kind = 0 AND dnd_schedule IS NOT NULL"#,
            principal
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Schedule {
            enabled: r.enabled,
            from: r.from,
            to: r.to,
            days: r.days,
            urgent: r.urgent,
            timezone: r.timezone,
        }))
    }

    /// Whether `s` puts its person in do not disturb at `at_ms` (Unix
    /// milliseconds): the database's check, for tests and previews.
    ///
    /// # Errors
    /// The database failed (a time zone it doesn't know included).
    pub async fn dnd_at(&self, s: &Schedule, at_ms: i64) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT readstate.dnd_at(
                 jsonb_build_object('enabled', $1::bool, 'from', $2::int, 'to', $3::int,
                                    'days', $4::int, 'urgent', $5::bool, 'timezone', $6::text),
                 to_timestamp($7::int8 / 1000.0)) AS "dnd!""#,
            s.enabled,
            s.from,
            s.to,
            s.days,
            s.urgent,
            s.timezone,
            at_ms,
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// How each of `people` takes an alert in `channel` (in `workspace`;
    /// none for a DM) now; those with nothing set aren't in the map
    /// ([`Hush::DEFAULT`]). One read.
    ///
    /// # Errors
    /// The database failed.
    pub async fn hush_among(
        &self,
        people: &[Uuid],
        channel: Uuid,
        workspace: Option<Uuid>,
    ) -> Result<HashMap<Uuid, Hush>, Error> {
        if people.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            r#"SELECT principal_id,
                      (array_agg(level ORDER BY scope_kind DESC)
                         FILTER (WHERE level IS NOT NULL))[1] AS level,
                      bool_or(coalesce(muted_until > now(), false)) AS "muted!",
                      bool_or(CASE WHEN scope_kind = 0 AND dnd_schedule IS NOT NULL
                                   THEN readstate.dnd_at(dnd_schedule, now())
                                   ELSE false END) AS "dnd!",
                      bool_or(CASE WHEN scope_kind = 0
                                   THEN coalesce((dnd_schedule ->> 'urgent')::bool, false)
                                   ELSE false END) AS "urgent!"
               FROM readstate.notification_prefs
               WHERE principal_id = ANY($1)
                 AND (scope_kind = 0
                      OR (scope_kind = 1 AND scope_id = $3)
                      OR (scope_kind = 2 AND scope_id = $2))
               GROUP BY principal_id"#,
            people,
            channel,
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let hush = Hush {
                    level: r
                        .level
                        .as_deref()
                        .and_then(Level::parse)
                        .unwrap_or(Level::DEFAULT),
                    muted: r.muted,
                    dnd: r.dnd,
                    urgent: r.urgent,
                };
                (r.principal_id, hush)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every level against every alert, muted or not, in the schedule or
    /// not: only an unmuted, undisturbed level at or above the alert's
    /// passes.
    #[test]
    fn the_matrix_of_levels_mutes_and_schedules() {
        let levels = [Level::All, Level::Mentions, Level::Nothing];
        for level in levels {
            for wanted in [Level::All, Level::Mentions] {
                for muted in [false, true] {
                    for dnd in [false, true] {
                        for urgent in [false, true] {
                            let hush = Hush {
                                level,
                                muted,
                                dnd,
                                urgent,
                            };
                            let by_level = match level {
                                Level::All => true,
                                Level::Mentions => wanted == Level::Mentions,
                                Level::Nothing => false,
                            };
                            assert_eq!(
                                hush.lets(wanted),
                                by_level && !muted && !dnd,
                                "{hush:?} {wanted:?}"
                            );
                            // Urgent: through the schedule only with the
                            // bypass; never through a mute or nothing.
                            assert_eq!(
                                hush.lets_urgent(wanted),
                                by_level && !muted && (!dnd || urgent),
                                "{hush:?} {wanted:?}"
                            );
                            assert_eq!(hush.breaks_through(), dnd && urgent);
                        }
                    }
                }
            }
        }
        assert!(Hush::DEFAULT.lets(Level::Mentions));
        assert!(!Hush::DEFAULT.lets(Level::All));
    }
}
