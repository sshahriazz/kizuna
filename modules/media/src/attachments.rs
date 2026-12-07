//! The attachments table (docs/03 §5.7): a row per file, from begun to
//! stored to sent (or cancelled, failed, swept).
//!
//! - **States** move one way: `uploading` → `ready` or `quarantined`
//!   ([`Attachments::stored`]) or `failed` ([`Attachments::failed`]);
//!   anything unsent → `deleted` (cancel, or the sweep).
//! - **Sent** is `message_id`, set in the send's own transaction
//!   ([`Attachments::attach_in`]) only for the sender's own `ready` files in
//!   that channel, not yet on a message; the app compares the count.
//! - **The sweep** ([`Attachments::sweep`]) takes files unsent a day
//!   after they were begun, whatever their state, marking them `deleted`
//!   before their bytes go (so a send can't take one mid-sweep); a deleted
//!   file keeps its `object_key` until [`Attachments::forget`] says its
//!   bytes are gone, so a failed delete is tried again.
//! - **Previews** (11.2, [`crate::previews`]) are rows of their own with
//!   `preview_of` set: never attached by themselves, they go on their
//!   original's message with it, and are cancelled and deleted with it.
//! - **Pictures** (11.5, [`crate::pictures`]) have no channel: a profile
//!   picture or a workspace icon, kept while in use (`used_at`).

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::Error;
use crate::pictures::Picture;

/// Where a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Uploading,
    Ready,
    Quarantined,
    Failed,
    Deleted,
}

impl State {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Uploading => "uploading",
            Self::Ready => "ready",
            Self::Quarantined => "quarantined",
            Self::Failed => "failed",
            Self::Deleted => "deleted",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "uploading" | "scanning" => Self::Uploading,
            "ready" => Self::Ready,
            "quarantined" => Self::Quarantined,
            "failed" => Self::Failed,
            _ => Self::Deleted,
        }
    }
}

/// A file begun ([`Attachments::begin`]); its name sealed by the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct New {
    pub id: Uuid,
    pub workspace: Option<Uuid>,
    /// `None` only for a picture.
    pub channel: Option<Uuid>,
    pub uploader: Uuid,
    pub key_id: Uuid,
    pub filename_ct: Vec<u8>,
    pub filename_nonce: Vec<u8>,
    pub size: i64,
    /// The upload token's SHA-256 (the token itself is never stored).
    pub upload_token_sha256: Vec<u8>,
    /// How long the token is good for.
    pub upload_secs: i64,
    /// A preview (11.2): the file it shows.
    pub preview_of: Option<Uuid>,
    /// A picture (11.5): which.
    pub picture: Option<Picture>,
}

/// What storing a file learned ([`Attachments::stored`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub object_key: String,
    pub content_type: String,
    pub sha256: Vec<u8>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// `Ready`, or `Quarantined` when a scanner refused it.
    pub state: State,
}

/// A file's stored preview (11.2), as its original shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub id: Uuid,
    pub content_type: String,
    pub width: i32,
    pub height: i32,
}

/// A file, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: Uuid,
    pub workspace_id: Option<Uuid>,
    /// `None` only for a picture (11.5).
    pub channel_id: Option<Uuid>,
    pub message_id: Option<Uuid>,
    pub uploader_id: Uuid,
    pub state: State,
    pub object_key: Option<String>,
    pub key_id: Uuid,
    pub filename_ct: Vec<u8>,
    pub filename_nonce: Vec<u8>,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    pub sha256: Option<Vec<u8>>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// A preview (11.2): the file it shows.
    pub preview_of: Option<Uuid>,
    /// Its stored preview, if any (read with the file; none from
    /// [`Attachments::claim_upload`]).
    pub preview: Option<Preview>,
    /// A video's or audio's length, as its sender's app said.
    pub duration_ms: Option<i32>,
    pub blurhash: Option<String>,
    /// A picture (11.5): which, and whether it is on a profile or a
    /// workspace now.
    pub picture: Option<Picture>,
    pub used: bool,
}

/// A row as the queries read it.
pub(crate) struct Row {
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Option<Uuid>,
    pub(crate) channel_id: Option<Uuid>,
    pub(crate) message_id: Option<Uuid>,
    pub(crate) uploader_id: Uuid,
    pub(crate) state: String,
    pub(crate) object_key: Option<String>,
    pub(crate) key_id: Uuid,
    pub(crate) filename_ct: Vec<u8>,
    pub(crate) filename_nonce: Vec<u8>,
    pub(crate) content_type: Option<String>,
    pub(crate) size_bytes: i64,
    pub(crate) sha256: Option<Vec<u8>>,
    pub(crate) width: Option<i32>,
    pub(crate) height: Option<i32>,
    pub(crate) preview_of: Option<Uuid>,
    pub(crate) duration_ms: Option<i32>,
    pub(crate) blurhash: Option<String>,
    pub(crate) picture: Option<String>,
    pub(crate) used: bool,
    pub(crate) p_id: Option<Uuid>,
    pub(crate) p_type: Option<String>,
    pub(crate) p_width: Option<i32>,
    pub(crate) p_height: Option<i32>,
}

impl From<Row> for Attachment {
    fn from(r: Row) -> Self {
        let preview = match (r.p_id, r.p_type, r.p_width, r.p_height) {
            (Some(id), Some(content_type), Some(width), Some(height)) => Some(Preview {
                id,
                content_type,
                width,
                height,
            }),
            _ => None,
        };
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            channel_id: r.channel_id,
            message_id: r.message_id,
            uploader_id: r.uploader_id,
            state: State::parse(&r.state),
            object_key: r.object_key,
            key_id: r.key_id,
            filename_ct: r.filename_ct,
            filename_nonce: r.filename_nonce,
            content_type: r.content_type,
            size_bytes: r.size_bytes,
            sha256: r.sha256,
            width: r.width,
            height: r.height,
            preview_of: r.preview_of,
            preview,
            duration_ms: r.duration_ms,
            blurhash: r.blurhash,
            picture: r.picture.as_deref().and_then(Picture::parse),
            used: r.used,
        }
    }
}

/// A file for the sweep: its id and where its bytes are, if stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sweepable {
    pub id: Uuid,
    pub object_key: Option<String>,
}

/// The attachments store.
#[derive(Debug, Clone)]
pub struct Attachments {
    pub(crate) pool: PgPool,
}

impl Attachments {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Records a file begun (`uploading`), in the caller's transaction
    /// (with its data key, if new).
    ///
    /// # Errors
    /// `Database` when Postgres fails (a size out of range included).
    pub async fn begin(conn: &mut PgConnection, new: &New) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO media.attachments
               (id, workspace_id, channel_id, uploader_id, state, key_id,
                filename_ct, filename_nonce, size_bytes, upload_token_sha256,
                upload_expires_at, preview_of, picture)
             VALUES ($1, $2, $3, $4, 'uploading', $5, $6, $7, $8, $9,
                     now() + $10::bigint * interval '1 second', $11, $12)",
            new.id,
            new.workspace,
            new.channel,
            new.uploader,
            new.key_id,
            new.filename_ct,
            new.filename_nonce,
            new.size,
            new.upload_token_sha256,
            new.upload_secs,
            new.preview_of,
            new.picture.map(Picture::as_str),
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    /// The files of `ids` that exist, in no order, each with its stored
    /// preview.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn get(&self, ids: &[Uuid]) -> Result<Vec<Attachment>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT a.id, a.workspace_id, a.channel_id, a.message_id, a.uploader_id, a.state,
                      a.object_key, a.key_id, a.filename_ct, a.filename_nonce, a.content_type,
                      a.size_bytes, a.sha256, a.width, a.height, a.preview_of, a.duration_ms,
                      a.blurhash, a.picture, a.used_at IS NOT NULL AS "used!",
                      p.id AS "p_id?", p.content_type AS "p_type?",
                      p.width AS "p_width?", p.height AS "p_height?"
               FROM media.attachments a
               LEFT JOIN media.attachments p ON p.id = a.preview_id AND p.state = 'ready'
               WHERE a.id = ANY($1)"#,
            ids,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Attachment::from).collect())
    }

    /// Takes `id`'s upload with its token (by hash): once, while it is
    /// `uploading` and the token good. `None`: no such file, the wrong
    /// token, taken already or expired (one answer for all).
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn claim_upload(
        &self,
        id: Uuid,
        token_sha256: &[u8],
    ) -> Result<Option<Attachment>, Error> {
        Ok(sqlx::query_as!(
            Row,
            r#"UPDATE media.attachments SET upload_token_sha256 = NULL
             WHERE id = $1 AND upload_token_sha256 = $2 AND state = 'uploading'
               AND upload_expires_at > now()
             RETURNING id, workspace_id, channel_id, message_id, uploader_id, state,
                       object_key, key_id, filename_ct, filename_nonce, content_type,
                       size_bytes, sha256, width, height, preview_of, duration_ms, blurhash,
                       picture, used_at IS NOT NULL AS "used!",
                       NULL::uuid AS "p_id?", NULL::text AS "p_type?",
                       NULL::int4 AS "p_width?", NULL::int4 AS "p_height?""#,
            id,
            token_sha256,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(Attachment::from))
    }

    /// Records `id` stored, if it was still `uploading`.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn stored(&self, id: Uuid, stored: &Stored) -> Result<bool, Error> {
        let done = sqlx::query!(
            "UPDATE media.attachments
             SET state = $2, object_key = $3, content_type = $4, sha256 = $5,
                 width = $6, height = $7
             WHERE id = $1 AND state = 'uploading'",
            id,
            stored.state.as_str(),
            stored.object_key,
            stored.content_type,
            stored.sha256,
            stored.width,
            stored.height,
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Records `id`'s upload failed, if it was still `uploading`.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn failed(&self, id: Uuid) -> Result<bool, Error> {
        let done = sqlx::query!(
            "UPDATE media.attachments SET state = 'failed'
             WHERE id = $1 AND state = 'uploading'",
            id,
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Cancels `uploader`'s unsent file `id`: `deleted`, with where its
    /// bytes were (to delete them), or `None` when it isn't theirs, was
    /// sent or is gone. Its previews are deleted in the same statement
    /// (their bytes go with the sweep).
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn cancel(&self, id: Uuid, uploader: Uuid) -> Result<Option<Sweepable>, Error> {
        let row = sqlx::query!(
            r#"WITH gone AS (
                 UPDATE media.attachments SET state = 'deleted', deleted_at = now()
                 WHERE id = $1 AND uploader_id = $2 AND message_id IS NULL
                   AND state <> 'deleted' AND used_at IS NULL
                 RETURNING id, object_key
               ), previews AS (
                 UPDATE media.attachments SET state = 'deleted', deleted_at = now()
                 WHERE preview_of IN (SELECT id FROM gone) AND state <> 'deleted'
               )
               SELECT id AS "id!", object_key FROM gone"#,
            id,
            uploader,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Sweepable {
            id: r.id,
            object_key: r.object_key,
        }))
    }

    /// In the send's transaction: puts `uploader`'s `ready`, unsent files
    /// `ids` in `channel` on `message`, with their stored previews. The
    /// answer is how many were; fewer than asked means some weren't
    /// theirs, ready or free, or were previews (roll back).
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn attach_in(
        conn: &mut PgConnection,
        ids: &[Uuid],
        uploader: Uuid,
        channel: Uuid,
        message: Uuid,
    ) -> Result<usize, Error> {
        if ids.is_empty() {
            return Ok(0);
        }
        let done = sqlx::query_scalar!(
            r#"WITH files AS (
                 UPDATE media.attachments SET message_id = $4
                 WHERE id = ANY($1) AND uploader_id = $2 AND channel_id = $3
                   AND state = 'ready' AND message_id IS NULL AND preview_of IS NULL
                 RETURNING id
               ), previews AS (
                 UPDATE media.attachments SET message_id = $4
                 WHERE preview_of IN (SELECT id FROM files) AND state = 'ready'
                   AND message_id IS NULL
               )
               SELECT count(*) AS "n!" FROM files"#,
            ids,
            uploader,
            channel,
            message,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(usize::try_from(done).unwrap_or(usize::MAX))
    }

    /// In the transaction deleting their message (7.1): files `ids` and
    /// their previews are `deleted` (no download is granted any more),
    /// with where their bytes are, to delete them after the commit.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn discard_in(
        conn: &mut PgConnection,
        ids: &[Uuid],
    ) -> Result<Vec<Sweepable>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            "UPDATE media.attachments SET state = 'deleted', deleted_at = now()
             WHERE (id = ANY($1) OR preview_of = ANY($1)) AND state <> 'deleted'
             RETURNING id, object_key",
            ids,
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Sweepable {
                id: r.id,
                object_key: r.object_key,
            })
            .collect())
    }

    /// Sweeps up to `limit` files of each sort: unsent and begun more than
    /// `age_secs` ago (now `deleted`, so no send can take them any more),
    /// and deleted ones whose bytes are still to go (cancelled, their
    /// message deleted (7.1), or a delete that failed or was cut off). The answer says where their bytes are; [`Self::forget`] them
    /// once gone.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn sweep(&self, age_secs: i64, limit: i64) -> Result<Vec<Sweepable>, Error> {
        let rows = sqlx::query!(
            "WITH orphans AS (
               SELECT id FROM media.attachments
               WHERE message_id IS NULL AND used_at IS NULL
                 AND created_at < now() - $1::bigint * interval '1 second'
                 AND (state <> 'deleted' OR object_key IS NOT NULL)
               ORDER BY created_at LIMIT $2
               FOR UPDATE SKIP LOCKED
             ), dropped AS (
               SELECT id FROM media.attachments
               WHERE state = 'deleted' AND object_key IS NOT NULL
               ORDER BY deleted_at LIMIT $2
               FOR UPDATE SKIP LOCKED
             )
             UPDATE media.attachments a
             SET state = 'deleted', deleted_at = coalesce(a.deleted_at, now())
             WHERE a.id IN (SELECT id FROM orphans UNION SELECT id FROM dropped)
             RETURNING a.id, a.object_key",
            age_secs,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| Sweepable {
                id: r.id,
                object_key: r.object_key,
            })
            .collect())
    }

    /// Records the bytes of deleted files `ids` gone.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn forget(&self, ids: &[Uuid]) -> Result<(), Error> {
        if ids.is_empty() {
            return Ok(());
        }
        sqlx::query!(
            "UPDATE media.attachments SET object_key = NULL
             WHERE id = ANY($1) AND state = 'deleted'",
            ids,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
