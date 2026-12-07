//! Previews (slice 11.2; docs/02 §9.42): a file's small image, made by the
//! sender's app (an image's thumbnail, a video's poster frame) and kept as
//! a file of its own (`preview_of` set), stored and served like any file.
//!
//! - **Begun** ([`Attachments::ready_for_preview_in`] then
//!   [`Attachments::begin`], in one transaction): only for the uploader's
//!   own original, `ready` and unsent, with no stored preview. What the
//!   app says the server can't read without decoding (a video's size, a
//!   length, a BlurHash) goes on the original; an earlier preview still
//!   uploading is superseded (`failed`).
//! - **Stored** ([`Attachments::preview_stored`]): once its bytes are in
//!   and fit (the app checks with [`crate::check::preview_fits`]), the
//!   original points at it, and it joins the original's message if that
//!   was sent meanwhile. Two at once: the first wins, the other is
//!   deleted (its bytes go with the sweep).

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Attachments, Error, State, Stored};

/// What the app says of an original that the server can't read from its
/// header (11.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Described<'a> {
    /// A video's width and height; kept only when the header gave none.
    pub size: Option<(i32, i32)>,
    pub duration_ms: Option<i32>,
    pub blurhash: Option<&'a str>,
}

impl Attachments {
    /// In the caller's transaction: whether `uploader`'s file `original`
    /// may have a preview begun now (theirs, `ready`, unsent, not itself
    /// a preview, none stored), and if so records `described` on it and
    /// supersedes any preview of it still uploading.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn ready_for_preview_in(
        conn: &mut PgConnection,
        (original, uploader): (Uuid, Uuid),
        described: &Described<'_>,
    ) -> Result<bool, Error> {
        let (w, h) = described.size.unzip();
        let done = sqlx::query!(
            "UPDATE media.attachments
             SET width = CASE WHEN width IS NULL OR height IS NULL THEN $3 ELSE width END,
                 height = CASE WHEN width IS NULL OR height IS NULL THEN $4 ELSE height END,
                 duration_ms = $5, blurhash = $6
             WHERE id = $1 AND uploader_id = $2 AND state = 'ready' AND message_id IS NULL
               AND preview_of IS NULL AND preview_id IS NULL AND picture IS NULL",
            original,
            uploader,
            w,
            h,
            described.duration_ms,
            described.blurhash,
        )
        .execute(&mut *conn)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        sqlx::query!(
            "UPDATE media.attachments SET state = 'failed'
             WHERE preview_of = $1 AND state = 'uploading'",
            original,
        )
        .execute(&mut *conn)
        .await?;
        Ok(true)
    }

    /// Records preview `id` stored, if it was still `uploading`; a `ready`
    /// one becomes its original's preview (and goes on its message, if
    /// sent). `false`: it was cancelled or superseded meanwhile, or its
    /// original has one already or is gone (then it is `deleted`, its
    /// bytes left to the sweep).
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn preview_stored(&self, id: Uuid, stored: &Stored) -> Result<bool, Error> {
        let mut tx = self.pool.begin().await?;
        let original = sqlx::query_scalar!(
            r#"UPDATE media.attachments
               SET state = $2, object_key = $3, content_type = $4, sha256 = $5,
                   width = $6, height = $7
               WHERE id = $1 AND state = 'uploading' AND preview_of IS NOT NULL
               RETURNING preview_of AS "preview_of!""#,
            id,
            stored.state.as_str(),
            stored.object_key,
            stored.content_type,
            stored.sha256,
            stored.width,
            stored.height,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(original) = original else {
            return Ok(false);
        };
        if stored.state != State::Ready {
            tx.commit().await?;
            return Ok(true);
        }
        let linked = sqlx::query_scalar!(
            "UPDATE media.attachments SET preview_id = $2
             WHERE id = $1 AND state = 'ready' AND preview_id IS NULL
             RETURNING message_id",
            original,
            id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let won = match linked {
            Some(message) => {
                sqlx::query!(
                    "UPDATE media.attachments SET message_id = $2 WHERE id = $1",
                    id,
                    message,
                )
                .execute(&mut *tx)
                .await?;
                true
            }
            None => {
                sqlx::query!(
                    "UPDATE media.attachments SET state = 'deleted', deleted_at = now()
                     WHERE id = $1",
                    id,
                )
                .execute(&mut *tx)
                .await?;
                false
            }
        };
        tx.commit().await?;
        Ok(won)
    }
}
