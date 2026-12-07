//! Group DMs (slice 9.2; docs/03 §5.4): a channel of kind `group_dm` with
//! no workspace and its participants in `channel_members`, as a DM's
//! ([`super::dms`]). Who may open one, add to it or leave it is the app's
//! to check; the participants are SpiceDB's `channel#participant` facts,
//! returned for the caller's authz outbox (the group as the aggregate).
//!
//! Opening one with the same people as an existing group gives that group:
//! the people's set is locked (a transaction-scoped advisory lock) while it
//! is looked for and made, so two opening it at once get the same one.

use kizuna_contract_authz::tuple::{self, Tuple};
use sqlx::PgConnection;
use uuid::Uuid;

use super::dms::{Dm, Opened};
use super::{Conversation, Error};

/// What [`Conversation::add_to_group_in`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    /// These were added (none: everyone was in it already); their facts
    /// are for the caller's authz outbox.
    People { added: Vec<Uuid>, facts: Vec<Tuple> },
    /// It would have held more than the most asked: nothing changed.
    TooMany,
}

/// `channel`'s participant fact for `person`.
fn participant(channel: Uuid, person: Uuid) -> Tuple {
    tuple::participant(&channel.to_string(), &person.to_string())
}

impl Conversation {
    /// The DM or group DM `channel` as `me` has it, if they are in it (and
    /// it isn't archived), read in the caller's transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn dm_in(
        conn: &mut PgConnection,
        channel: Uuid,
        me: Uuid,
    ) -> Result<Option<Dm>, Error> {
        let row = sqlx::query!(
            r#"SELECT c.id, c.created_by, c.kind = 'group_dm' AS "group!", c.name,
                      (extract(epoch FROM c.created_at) * 1000)::bigint AS "created_ms!",
                      (extract(epoch FROM m.joined_at) * 1000)::bigint AS "joined_ms!",
                      ARRAY(SELECT o.principal_id FROM conversation.channel_members o
                            WHERE o.channel_id = c.id AND o.principal_id <> $2
                            ORDER BY o.principal_id) AS "others!"
               FROM conversation.channels c
               JOIN conversation.channel_members m ON m.channel_id = c.id AND m.principal_id = $2
               WHERE c.id = $1 AND c.kind IN ('dm', 'group_dm') AND c.archived_at IS NULL"#,
            channel,
            me
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| Dm {
            channel: r.id,
            created_by: r.created_by,
            created_at_ms: r.created_ms,
            joined_at_ms: r.joined_ms,
            others: r.others,
            group: r.group,
            name: r.name,
        }))
    }

    /// The group DM of `me` and `others` (at least two, not `me`), made if
    /// no group has exactly these people, in the caller's transaction.
    ///
    /// # Errors
    /// The database failed.
    pub async fn open_group_in(
        conn: &mut PgConnection,
        me: Uuid,
        others: &[Uuid],
    ) -> Result<Opened, Error> {
        let mut people: Vec<Uuid> = others.iter().copied().chain([me]).collect();
        people.sort_unstable();
        people.dedup();
        let set: String = people.iter().map(Uuid::to_string).collect();
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('conversation.group_dm:' || $1, 0))",
            set
        )
        .execute(&mut *conn)
        .await?;
        let found = sqlx::query_scalar!(
            r#"SELECT c.id
               FROM conversation.channel_members mine
               JOIN conversation.channels c
                 ON c.id = mine.channel_id AND c.kind = 'group_dm' AND c.archived_at IS NULL
               WHERE mine.principal_id = $1
                 AND ARRAY(SELECT m.principal_id FROM conversation.channel_members m
                           WHERE m.channel_id = c.id ORDER BY m.principal_id) = $2
               ORDER BY c.id DESC
               LIMIT 1"#,
            me,
            &people
        )
        .fetch_optional(&mut *conn)
        .await?;
        let (channel, made) = match found {
            Some(id) => (id, false),
            None => {
                let id = Uuid::now_v7();
                sqlx::query!(
                    r#"WITH made AS (
                         INSERT INTO conversation.channels (id, kind, created_by)
                         VALUES ($1, 'group_dm', $2)
                         RETURNING id
                       )
                       INSERT INTO conversation.channel_members (channel_id, principal_id)
                       SELECT made.id, p FROM made, unnest($3::uuid[]) AS p"#,
                    id,
                    me,
                    &people
                )
                .execute(&mut *conn)
                .await?;
                (id, true)
            }
        };
        let dm = Self::dm_in(conn, channel, me)
            .await?
            .ok_or_else(|| Error::Database("the group went".into()))?;
        let facts = if made {
            people.iter().map(|p| participant(channel, *p)).collect()
        } else {
            Vec::new()
        };
        Ok(Opened { dm, made, facts })
    }

    /// Adds `people` to group DM `channel`, unless it would then hold more
    /// than `max`; those in it already are skipped. The group's row is
    /// locked first, so two adding at once count right. The caller checked
    /// it is a group they are in.
    ///
    /// # Errors
    /// The database failed.
    pub async fn add_to_group_in(
        conn: &mut PgConnection,
        channel: Uuid,
        people: &[Uuid],
        max: usize,
    ) -> Result<Added, Error> {
        sqlx::query!(
            "SELECT id FROM conversation.channels WHERE id = $1 AND kind = 'group_dm' FOR UPDATE",
            channel
        )
        .fetch_optional(&mut *conn)
        .await?;
        let inside = sqlx::query_scalar!(
            "SELECT principal_id FROM conversation.channel_members WHERE channel_id = $1",
            channel
        )
        .fetch_all(&mut *conn)
        .await?;
        let mut new: Vec<Uuid> = people
            .iter()
            .filter(|p| !inside.contains(p))
            .copied()
            .collect();
        new.sort_unstable();
        new.dedup();
        if inside.len() + new.len() > max {
            return Ok(Added::TooMany);
        }
        sqlx::query!(
            r#"INSERT INTO conversation.channel_members (channel_id, principal_id)
               SELECT $1, p FROM unnest($2::uuid[]) AS p
               ON CONFLICT DO NOTHING"#,
            channel,
            &new
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            "UPDATE conversation.channels SET updated_at = now() WHERE id = $1",
            channel
        )
        .execute(&mut *conn)
        .await?;
        let facts = new.iter().map(|p| participant(channel, *p)).collect();
        Ok(Added::People { added: new, facts })
    }

    /// Names group DM `channel` (`None` removes the name); whether it
    /// changed.
    ///
    /// # Errors
    /// The database failed.
    pub async fn rename_group_in(
        conn: &mut PgConnection,
        channel: Uuid,
        name: Option<&str>,
    ) -> Result<bool, Error> {
        let done = sqlx::query!(
            r#"UPDATE conversation.channels SET name = $2, updated_at = now()
               WHERE id = $1 AND kind = 'group_dm' AND name IS DISTINCT FROM $2"#,
            channel,
            name
        )
        .execute(&mut *conn)
        .await?;
        Ok(done.rows_affected() > 0)
    }

    /// `me` leaves group DM `channel`: their participant fact to delete
    /// when they were in it. The last to leave archives it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn leave_group_in(
        conn: &mut PgConnection,
        channel: Uuid,
        me: Uuid,
    ) -> Result<Option<Tuple>, Error> {
        let gone = sqlx::query!(
            r#"DELETE FROM conversation.channel_members m
               USING conversation.channels c
               WHERE m.channel_id = $1 AND m.principal_id = $2
                 AND c.id = m.channel_id AND c.kind = 'group_dm'"#,
            channel,
            me
        )
        .execute(&mut *conn)
        .await?;
        if gone.rows_affected() == 0 {
            return Ok(None);
        }
        // The group's threads they followed go with it (9.3).
        sqlx::query!(
            r#"DELETE FROM conversation.channel_members m
               USING conversation.channels t
               WHERE m.principal_id = $2 AND t.id = m.channel_id
                 AND t.parent_id = $1 AND t.kind = 'thread'"#,
            channel,
            me
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query!(
            r#"UPDATE conversation.channels c
               SET archived_at = now(), updated_at = now()
               WHERE c.id = $1 AND NOT EXISTS
                 (SELECT 1 FROM conversation.channel_members m WHERE m.channel_id = c.id)"#,
            channel
        )
        .execute(&mut *conn)
        .await?;
        Ok(Some(participant(channel, me)))
    }
}
