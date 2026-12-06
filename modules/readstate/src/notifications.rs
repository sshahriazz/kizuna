//! The inbox (slice 13.1; docs/03 §5.6): one row per person told about a
//! direct mention, a reply to their message or a reaction to it.
//!
//! - **Written with its cause:** [`ReadStates::notify_in`] and
//!   [`ReadStates::notify_reaction_in`] run in the caller's transaction
//!   (the send's, the reaction's), so a notification exists exactly when
//!   what caused it committed, survives a restart, and is never written
//!   twice. One per person and message for mentions and replies; a
//!   reaction taken back takes its notification with it
//!   ([`ReadStates::unnotify_reaction_in`]), and a deleted message all of
//!   its own ([`ReadStates::unnotify_message_in`], 7.1).
//! - **The text isn't here:** a row points at its message, which stays
//!   sealed; the app opens it for the reader.
//! - **Who may see the channel** is the app's to check when it lists or
//!   counts, so a lost permission hides what was there.
//! - **Kept 90 days** in monthly partitions by id ([`maintain`]).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{Error, ReadStates};

/// How long notifications are kept.
pub const KEEP_DAYS: i32 = 90;
/// How many months of partitions are made ahead.
pub const AHEAD_MONTHS: i32 = 2;

/// What a notification is about (`readstate.notifications.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Mention,
    Reply,
    Reaction,
}

impl Kind {
    #[must_use]
    pub const fn as_db(self) -> i16 {
        match self {
            Self::Mention => 1,
            Self::Reply => 2,
            Self::Reaction => 3,
        }
    }

    #[must_use]
    pub const fn from_db(v: i16) -> Option<Self> {
        match v {
            1 => Some(Self::Mention),
            2 => Some(Self::Reply),
            3 => Some(Self::Reaction),
            _ => None,
        }
    }
}

/// One to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct New {
    pub principal: Uuid,
    pub kind: Kind,
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    pub message: Uuid,
    pub actor: Uuid,
    /// A reaction's.
    pub emoji: Option<String>,
}

/// One as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub principal: Uuid,
    pub id: Uuid,
    pub kind: Kind,
    pub workspace: Option<Uuid>,
    pub channel: Uuid,
    pub message: Uuid,
    pub actor: Uuid,
    pub emoji: Option<String>,
    pub read: bool,
}

/// Which notifications a change applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which<'a> {
    Ids(&'a [Uuid]),
    All,
    Channel(Uuid),
}

struct Row {
    principal_id: Uuid,
    id: Uuid,
    kind: i16,
    workspace_id: Option<Uuid>,
    channel_id: Uuid,
    message_id: Uuid,
    actor_id: Uuid,
    emoji: Option<String>,
    read: bool,
}

impl Row {
    fn into_notification(self) -> Option<Notification> {
        Some(Notification {
            principal: self.principal_id,
            id: self.id,
            kind: Kind::from_db(self.kind)?,
            workspace: self.workspace_id,
            channel: self.channel_id,
            message: self.message_id,
            actor: self.actor_id,
            emoji: self.emoji,
            read: self.read,
        })
    }
}

fn kept(rows: Vec<Row>) -> Vec<Notification> {
    rows.into_iter()
        .filter_map(Row::into_notification)
        .collect()
}

/// What [`maintain`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Maintained {
    pub made: i32,
    pub dropped: i32,
    /// Rows in the DEFAULT partition: should be none.
    pub in_default: i64,
}

/// Makes this month's partition and the next `ahead_months`, and drops
/// those wholly older than `keep_days`. Idempotent.
///
/// # Errors
/// The database failed, or the bounds are out of range.
pub async fn maintain(
    pool: &PgPool,
    keep_days: i32,
    ahead_months: i32,
) -> Result<Maintained, Error> {
    let row = sqlx::query!(
        r#"SELECT made AS "made!", dropped AS "dropped!", in_default AS "in_default!"
           FROM readstate.maintain_notifications($1, $2)"#,
        keep_days,
        ahead_months
    )
    .fetch_one(pool)
    .await?;
    Ok(Maintained {
        made: row.made,
        dropped: row.dropped,
        in_default: row.in_default,
    })
}

impl ReadStates {
    /// Writes `new` in the caller's transaction (`conn`), one statement;
    /// a person already told about the same message is skipped (one
    /// notification per person and message). What was written.
    ///
    /// # Errors
    /// The database failed.
    pub async fn notify_in(
        conn: &mut PgConnection,
        new: &[New],
    ) -> Result<Vec<Notification>, Error> {
        if new.is_empty() {
            return Ok(Vec::new());
        }
        let mut principals = Vec::with_capacity(new.len());
        let mut ids = Vec::with_capacity(new.len());
        let mut kinds = Vec::with_capacity(new.len());
        let mut workspaces: Vec<Option<Uuid>> = Vec::with_capacity(new.len());
        let mut channels = Vec::with_capacity(new.len());
        let mut messages = Vec::with_capacity(new.len());
        let mut actors = Vec::with_capacity(new.len());
        let mut emojis: Vec<Option<String>> = Vec::with_capacity(new.len());
        for n in new {
            principals.push(n.principal);
            ids.push(Uuid::now_v7());
            kinds.push(n.kind.as_db());
            workspaces.push(n.workspace);
            channels.push(n.channel);
            messages.push(n.message);
            actors.push(n.actor);
            emojis.push(n.emoji.clone());
        }
        let rows = sqlx::query_as!(
            Row,
            r#"INSERT INTO readstate.notifications
                 (principal_id, id, kind, workspace_id, channel_id, message_id, actor_id, emoji)
               SELECT n.p, n.id, n.k, n.w, n.c, n.m, n.a, n.e
               FROM unnest($1::uuid[], $2::uuid[], $3::smallint[], $4::uuid[], $5::uuid[],
                           $6::uuid[], $7::uuid[], $8::text[]) AS n(p, id, k, w, c, m, a, e)
               WHERE n.k = 3 OR NOT EXISTS (
                 SELECT 1 FROM readstate.notifications x
                 WHERE x.principal_id = n.p AND x.message_id = n.m AND x.kind IN (1, 2))
               RETURNING principal_id, id, kind, workspace_id, channel_id, message_id,
                         actor_id, emoji, read_at IS NOT NULL AS "read!""#,
            &principals,
            &ids,
            &kinds,
            &workspaces as &[Option<Uuid>],
            &channels,
            &messages,
            &actors,
            &emojis as &[Option<String>]
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(kept(rows))
    }

    /// Tells `new.principal` of a reaction (`new.kind` must be
    /// [`Kind::Reaction`]) in the caller's transaction, unless they were
    /// told of the same one (who, emoji, message) already. The reaction's
    /// transaction holds its message's row, so this can't race itself.
    ///
    /// # Errors
    /// The database failed.
    pub async fn notify_reaction_in(
        conn: &mut PgConnection,
        new: &New,
    ) -> Result<Option<Notification>, Error> {
        let row = sqlx::query_as!(
            Row,
            r#"INSERT INTO readstate.notifications
                 (principal_id, id, kind, workspace_id, channel_id, message_id, actor_id, emoji)
               SELECT $1, $2, 3, $3, $4, $5, $6, $7
               WHERE NOT EXISTS (
                 SELECT 1 FROM readstate.notifications
                 WHERE principal_id = $1 AND message_id = $5 AND kind = 3
                   AND actor_id = $6 AND emoji = $7)
               RETURNING principal_id, id, kind, workspace_id, channel_id, message_id,
                         actor_id, emoji, read_at IS NOT NULL AS "read!""#,
            new.principal,
            Uuid::now_v7(),
            new.workspace,
            new.channel,
            new.message,
            new.actor,
            new.emoji.as_deref()
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.and_then(Row::into_notification))
    }

    /// Takes away the notification of `actor`'s `emoji` on `message` that
    /// `principal` has, in the caller's transaction; its id, if there was
    /// one.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unnotify_reaction_in(
        conn: &mut PgConnection,
        principal: Uuid,
        (message, actor, emoji): (Uuid, Uuid, &str),
    ) -> Result<Option<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "DELETE FROM readstate.notifications
             WHERE principal_id = $1 AND message_id = $2 AND kind = 3
               AND actor_id = $3 AND emoji = $4
             RETURNING id",
            principal,
            message,
            actor,
            emoji
        )
        .fetch_optional(&mut *conn)
        .await?)
    }

    /// Takes away every notification about `message` (it was deleted,
    /// 7.1), in the caller's transaction: who had one, its id and kind.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unnotify_message_in(
        conn: &mut PgConnection,
        message: Uuid,
    ) -> Result<Vec<(Uuid, Uuid, Kind)>, Error> {
        let rows = sqlx::query!(
            "DELETE FROM readstate.notifications WHERE message_id = $1
             RETURNING principal_id, id, kind",
            message
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| Some((r.principal_id, r.id, Kind::from_db(r.kind)?)))
            .collect())
    }

    /// `principal`'s notifications newest first, of `kind` (none: all),
    /// before `before` (none: the newest), at most `limit`.
    ///
    /// # Errors
    /// The database failed.
    pub async fn notifications(
        &self,
        principal: Uuid,
        kind: Option<Kind>,
        before: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<Notification>, Error> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT principal_id, id, kind, workspace_id, channel_id, message_id, actor_id,
                      emoji, read_at IS NOT NULL AS "read!"
               FROM readstate.notifications
               WHERE principal_id = $1 AND ($2::smallint IS NULL OR kind = $2)
                 AND ($3::uuid IS NULL OR id < $3)
               ORDER BY id DESC
               LIMIT $4"#,
            principal,
            kind.map(Kind::as_db),
            before,
            limit
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(kept(rows))
    }

    /// `principal`'s unread notifications counted per channel and kind.
    ///
    /// # Errors
    /// The database failed.
    pub async fn unread_counts(&self, principal: Uuid) -> Result<Vec<(Uuid, Kind, i64)>, Error> {
        let rows = sqlx::query!(
            r#"SELECT channel_id, kind, count(*) AS "n!"
               FROM readstate.notifications
               WHERE principal_id = $1 AND read_at IS NULL
               GROUP BY channel_id, kind"#,
            principal
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| Some((r.channel_id, Kind::from_db(r.kind)?, r.n)))
            .collect())
    }

    /// Marks `which` of `principal`'s notifications read (`read`) or
    /// unread; how many changed.
    ///
    /// # Errors
    /// The database failed.
    pub async fn set_read(
        &self,
        principal: Uuid,
        which: Which<'_>,
        read: bool,
    ) -> Result<u64, Error> {
        let (ids, all, channel) = match which {
            Which::Ids(ids) => (Some(ids), false, None),
            Which::All => (None, true, None),
            Which::Channel(c) => (None, false, Some(c)),
        };
        let done = sqlx::query!(
            "UPDATE readstate.notifications
             SET read_at = CASE WHEN $5 THEN now() END
             WHERE principal_id = $1
               AND ($2 OR id = ANY($3) OR channel_id = $4)
               AND (read_at IS NULL) = $5",
            principal,
            all,
            ids.unwrap_or(&[]) as &[Uuid],
            channel,
            read
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}
