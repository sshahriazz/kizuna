//! A channel's files (slice 11.4; docs/02 §9.44): the right panel's list.
//! Sent, ready files of one channel (never a preview: it comes with its
//! file), newest first, a page at a time by id, filtered by the kind of
//! their sniffed type. One index range read (`attachments_by_channel`).

use uuid::Uuid;

use crate::Error;
use crate::attachments::{Attachment, Attachments, Row};

/// Which files, by their sniffed type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kinds {
    Any,
    /// `image/*`
    Images,
    /// `video/*`
    Videos,
    /// `audio/*`
    Audio,
    /// Everything else.
    Other,
}

impl Kinds {
    fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Images => "image",
            Self::Videos => "video",
            Self::Audio => "audio",
            Self::Other => "other",
        }
    }
}

impl Attachments {
    /// Up to `limit` of `channel`'s sent files of `kinds`, newest first,
    /// older than `before` when given; each with its stored preview.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn in_channel(
        &self,
        channel: Uuid,
        before: Option<Uuid>,
        kinds: Kinds,
        limit: i64,
    ) -> Result<Vec<Attachment>, Error> {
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
               WHERE a.channel_id = $1 AND a.state = 'ready'
                 AND a.message_id IS NOT NULL AND a.preview_of IS NULL
                 AND ($2::uuid IS NULL OR a.id < $2)
                 AND CASE $3::text
                       WHEN 'any' THEN true
                       WHEN 'other' THEN split_part(coalesce(a.content_type, ''), '/', 1)
                                         NOT IN ('image', 'video', 'audio')
                       ELSE split_part(coalesce(a.content_type, ''), '/', 1) = $3
                     END
               ORDER BY a.id DESC
               LIMIT $4"#,
            channel,
            before,
            kinds.as_str(),
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Attachment::from).collect())
    }
}
