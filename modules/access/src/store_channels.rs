//! A private channel's people (slice 5.2; docs/03 §5.3): the minimal
//! access list, people only, at a level (see, post, manage). Roles and
//! public channels' access are the full editor's (10.2, through
//! [`Store::set_access`]). Each change is relationships for the caller's
//! [`crate::outbox::record`], in the caller's transaction.

use std::collections::{HashMap, HashSet};

use kizuna_contract_authz::Rule;
use kizuna_contract_authz::tuple;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Store, insert_access};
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

    /// `person`'s level in `channel` by name (not through a role).
    ///
    /// # Errors
    /// The database failed.
    pub async fn level_in(
        conn: &mut PgConnection,
        channel: Uuid,
        person: Uuid,
    ) -> Result<Option<Level>, Error> {
        let rules = sqlx::query_scalar!(
            "SELECT rule FROM access.channel_access
             WHERE channel_id = $1 AND subject_kind = 1 AND subject_id = $2",
            channel,
            person
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(Level::of(&rules))
    }

    /// Puts `person` in `channel` at `level` by name (in the caller's
    /// transaction): the rules it needs are written, the others taken
    /// away. The changes, and their level before (`None`: not in it by
    /// name).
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
        let before = Self::level_in(conn, channel, person).await?;
        let had: Vec<Rule> = before.map_or(&[][..], Level::rules).to_vec();
        let who = Who::Person(person);
        let mut changes = Vec::new();
        for rule in Rule::ALL {
            let (wanted, there) = (level.rules().contains(&rule), had.contains(&rule));
            if wanted && !there {
                changes.push(insert_access(conn, workspace, channel, rule, who, by).await?);
            } else if !wanted && there {
                sqlx::query!(
                    "DELETE FROM access.channel_access
                     WHERE channel_id = $1 AND rule = $2 AND subject_kind = 1 AND subject_id = $3",
                    channel,
                    rule.name(),
                    person
                )
                .execute(&mut *conn)
                .await?;
                changes.push(Change::delete(tuple::access(
                    &channel.to_string(),
                    rule,
                    &who.subject(),
                )));
            }
        }
        Ok((changes, before))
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
        let gone = sqlx::query_scalar!(
            "DELETE FROM access.channel_access
             WHERE channel_id = $1 AND subject_kind = 1 AND subject_id = $2
             RETURNING rule",
            channel,
            person
        )
        .fetch_all(&mut *conn)
        .await?;
        let subject = Who::Person(person).subject();
        Ok(Rule::ALL
            .into_iter()
            .filter(|r| gone.iter().any(|g| g == r.name()))
            .map(|r| Change::delete(tuple::access(&channel.to_string(), r, &subject)))
            .collect())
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
