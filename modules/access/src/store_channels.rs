//! A private channel's people (slice 5.2; docs/03 §5.3): the minimal
//! access list, people only, at a level (see, post, manage), and who is in
//! each channel. The full editor (roles, ends, public channels) is
//! `store_access.rs` (10.2). Each change is relationships for the
//! caller's [`crate::outbox::record`], in the caller's transaction.

use std::collections::{HashMap, HashSet};

use kizuna_contract_authz::{Capability, Rule};
use sqlx::PgConnection;
use uuid::Uuid;

use super::Store;
use crate::outbox::Change;
use crate::{Error, Who};

/// What someone may do in a channel; each includes the ones before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    See,
    Post,
    Manage,
}

impl Level {
    /// The rules stored for it.
    #[must_use]
    pub fn rules(self) -> &'static [Rule] {
        match self {
            Self::See => &[Rule::Viewer],
            Self::Post => &[Rule::Viewer, Rule::Poster],
            Self::Manage => &[Rule::Viewer, Rule::Poster, Rule::Manager],
        }
    }

    /// The level stored rules give (the highest), if any.
    #[must_use]
    pub fn of(rules: &[String]) -> Option<Self> {
        let has = |r: Rule| rules.iter().any(|x| x == r.name());
        if has(Rule::Manager) {
            Some(Self::Manage)
        } else if has(Rule::Poster) {
            Some(Self::Post)
        } else if has(Rule::Viewer) {
            Some(Self::See)
        } else {
            None
        }
    }
}

impl Store {
    /// A new private channel's access (5.2), in the caller's transaction:
    /// its creator manages it and `people` post in it; the base role
    /// can't see it. Returns the relationship changes.
    ///
    /// # Errors
    /// The database failed.
    pub async fn new_private_channel(
        conn: &mut PgConnection,
        workspace: Uuid,
        channel: Uuid,
        creator: Uuid,
        people: &[Uuid],
    ) -> Result<Vec<Change>, Error> {
        let mut changes =
            Self::set_level_in(conn, workspace, channel, creator, Level::Manage, creator)
                .await?
                .0;
        for &person in people.iter().filter(|p| **p != creator) {
            changes.extend(
                Self::set_level_in(conn, workspace, channel, person, Level::Post, creator)
                    .await?
                    .0,
            );
        }
        Ok(changes)
    }

    /// A new announcement channel's access (G152), in the caller's
    /// transaction. Everyone (the base role) sees it; those trusted with
    /// everyone's messages (`manage_messages`: Moderators and Admins, by
    /// default) post in it, for as long as they are; its creator manages it. `people`: a private
    /// one's, who see it instead of everyone, and only its managers post.
    /// Who posts is the channel's access list, so its managers change it
    /// there like any other's. Returns the relationship changes.
    ///
    /// # Errors
    /// [`Error::NotFound`] when the workspace has no base role; the
    /// database failed.
    pub async fn new_announcement_channel(
        conn: &mut PgConnection,
        workspace: Uuid,
        channel: Uuid,
        creator: Uuid,
        people: Option<&[Uuid]>,
    ) -> Result<Vec<Change>, Error> {
        let mut entries: Vec<(Who, Level, Option<i64>)> = Vec::new();
        if let Some(people) = people {
            entries.extend(people.iter().map(|p| (Who::Person(*p), Level::See, None)));
        } else {
            let base = sqlx::query_scalar!(
                "SELECT id FROM access.roles WHERE workspace_id = $1 AND is_base",
                workspace
            )
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(Error::NotFound("base role"))?;
            entries.push((Who::Role(base), Level::See, None));
            let trusted = sqlx::query!(
                "SELECT subject_kind, subject_id,
                        (extract(epoch FROM until) * 1000)::int8 AS until_ms
                 FROM access.workspace_grants
                 WHERE workspace_id = $1 AND capability = $2 AND subject_id <> $3
                   AND (until IS NULL OR until > now())",
                workspace,
                Capability::ManageMessages.name(),
                base
            )
            .fetch_all(&mut *conn)
            .await?;
            entries.extend(trusted.into_iter().map(|t| {
                let who = if t.subject_kind == Who::Role(t.subject_id).kind() {
                    Who::Role(t.subject_id)
                } else {
                    Who::Person(t.subject_id)
                };
                (who, Level::Post, t.until_ms)
            }));
        }
        entries.retain(|(who, ..)| *who != Who::Person(creator));
        entries.push((Who::Person(creator), Level::Manage, None));
        let mut changes = Vec::new();
        for (who, level, until) in entries {
            changes.extend(
                Self::set_level_for_in(conn, workspace, channel, who, level, until, creator)
                    .await?
                    .0,
            );
        }
        Ok(changes)
    }

    /// Who of `people` may post in `channel` of `workspace` by its lists:
    /// a poster or manager by name or through a role, or someone who
    /// manages every channel. The owner isn't on any list (they may
    /// always). For telling people about a channel just made, before
    /// SpiceDB has it; the server's checks never use it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn posting_among(
        &self,
        workspace: Uuid,
        channel: Uuid,
        people: &[Uuid],
    ) -> Result<HashSet<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            r#"WITH may AS (
                 SELECT subject_kind, subject_id FROM access.channel_access
                 WHERE channel_id = $2 AND rule IN ('poster', 'manager')
                   AND (until IS NULL OR until > now())
                 UNION
                 SELECT subject_kind, subject_id FROM access.workspace_grants
                 WHERE workspace_id = $1 AND capability = 'manage_channels'
                   AND (until IS NULL OR until > now())
               )
               SELECT subject_id AS "person!" FROM may
               WHERE subject_kind = 1 AND subject_id = ANY($3)
               UNION
               SELECT m.principal_id FROM may
               JOIN access.member_roles m
                 ON m.role_id = may.subject_id AND m.workspace_id = $1
               WHERE may.subject_kind = 0 AND m.principal_id = ANY($3)
                 AND (m.until IS NULL OR m.until > now())"#,
            workspace,
            channel,
            people
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }

    /// `person`'s level in `channel` by name (not through a role).
    ///
    /// # Errors
    /// The database failed.
    pub async fn level_in(
        conn: &mut PgConnection,
        channel: Uuid,
        person: Uuid,
    ) -> Result<Option<Level>, Error> {
        Ok(Self::level_of_in(conn, channel, Who::Person(person))
            .await?
            .map(|(level, _)| level))
    }

    /// Puts `person` in `channel` at `level` by name, for good (in the
    /// caller's transaction); [`Store::set_level_for_in`] for a person.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_level_in(
        conn: &mut PgConnection,
        workspace: Uuid,
        channel: Uuid,
        person: Uuid,
        level: Level,
        by: Uuid,
    ) -> Result<(Vec<Change>, Option<Level>), Error> {
        Self::set_level_for_in(
            conn,
            workspace,
            channel,
            Who::Person(person),
            level,
            None,
            by,
        )
        .await
    }

    /// Takes `person` out of `channel` by name (in the caller's
    /// transaction); access through a role stays. The changes (none when
    /// they weren't in it by name).
    ///
    /// # Errors
    /// The database failed.
    pub async fn remove_person_in(
        conn: &mut PgConnection,
        channel: Uuid,
        person: Uuid,
    ) -> Result<Vec<Change>, Error> {
        Self::remove_who_in(conn, channel, Who::Person(person)).await
    }

    /// How many people each channel of `workspace` has by its access
    /// list: by name, or holding a role on it (until they end). A public
    /// channel's count here leaves out the base role (everyone): its
    /// members are the workspace's.
    ///
    /// # Errors
    /// The database failed.
    pub async fn people_counts(&self, workspace: Uuid) -> Result<HashMap<Uuid, i64>, Error> {
        let rows = sqlx::query!(
            r#"SELECT channel_id AS "channel_id!", count(DISTINCT person) AS "n!" FROM (
                 SELECT a.channel_id, a.subject_id AS person FROM access.channel_access a
                 WHERE a.workspace_id = $1 AND a.subject_kind = 1
                   AND (a.until IS NULL OR a.until > now())
                 UNION ALL
                 SELECT a.channel_id, m.principal_id FROM access.channel_access a
                 JOIN access.member_roles m
                   ON m.role_id = a.subject_id AND m.workspace_id = a.workspace_id
                 WHERE a.workspace_id = $1 AND a.subject_kind = 0
                   AND (a.until IS NULL OR a.until > now())
                   AND (m.until IS NULL OR m.until > now())
               ) x GROUP BY channel_id"#,
            workspace
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| (r.channel_id, r.n)).collect())
    }

    /// Who is in `channel` of `workspace` by its access list (by name, or
    /// holding a role on it, until they end), at most `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn people_of(
        &self,
        workspace: Uuid,
        channel: Uuid,
        limit: i64,
    ) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT DISTINCT person AS "person!" FROM (
                 SELECT a.subject_id AS person FROM access.channel_access a
                 WHERE a.channel_id = $2 AND a.subject_kind = 1
                   AND (a.until IS NULL OR a.until > now())
                 UNION ALL
                 SELECT m.principal_id FROM access.channel_access a
                 JOIN access.member_roles m
                   ON m.role_id = a.subject_id AND m.workspace_id = $1
                 WHERE a.channel_id = $2 AND a.subject_kind = 0
                   AND (a.until IS NULL OR a.until > now())
                   AND (m.until IS NULL OR m.until > now())
               ) x ORDER BY 1 LIMIT $3"#,
            workspace,
            channel,
            limit
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The channels of `workspace` whose access list names `person`, or a
    /// role they hold: those they are in (a team's sidebar lists its
    /// private ones from this; seeing a channel because one manages every
    /// channel isn't being in it).
    ///
    /// # Errors
    /// The database failed.
    pub async fn channels_of(&self, workspace: Uuid, person: Uuid) -> Result<HashSet<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT DISTINCT a.channel_id AS "id!" FROM access.channel_access a
               WHERE a.workspace_id = $1 AND (a.until IS NULL OR a.until > now())
                 AND ((a.subject_kind = 1 AND a.subject_id = $2)
                      OR (a.subject_kind = 0 AND a.subject_id IN (
                            SELECT role_id FROM access.member_roles
                            WHERE workspace_id = $1 AND principal_id = $2
                              AND (until IS NULL OR until > now()))))"#,
            workspace,
            person
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect())
    }
}
