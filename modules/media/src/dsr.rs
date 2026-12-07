//! What media keeps about a person, for their data export (slice 14.1):
//! their uploads' rows (the files themselves, and their names, the app
//! opens); and their erasure (14.2): every upload deleted.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::Error;
use crate::attachments::{Attachments, Sweepable};

/// One table's rows about the person (`$where`, `$1` the person) as a
/// JSON array: every column but ciphertexts, nonces, hashes and object
/// keys (`*_ct`, `*_nonce`, `*_hash`, `*_sha256`, `*object_key`), which
/// are either not theirs to read or opened by the app.
macro_rules! rows {
    ($table:literal, $where:literal) => {
        concat!(
            "(SELECT COALESCE(jsonb_agg(c.r), '[]'::jsonb) FROM ",
            $table,
            " t CROSS JOIN LATERAL (SELECT jsonb_object_agg(k, v) AS r FROM jsonb_each(to_jsonb(t)) AS e(k, v) \
             WHERE k !~ '(_ct|_nonce|_hash|_sha256|object_key)$') c WHERE ",
            $where,
            ")"
        )
    };
}

impl Attachments {
    /// What this module keeps about `principal`, for their data export
    /// (14.1; docs/03 §12.2): a JSON object of each table's rows about
    /// them, by table (`media.attachments`).
    ///
    /// # Errors
    /// The database failed.
    pub async fn personal_data(&self, principal: Uuid) -> Result<String, Error> {
        Ok(sqlx::query_scalar::<_, String>(concat!(
            "SELECT jsonb_build_object(",
            "'media.attachments', ",
            rows!("media.attachments", "t.uploader_id = $1"),
            ")::text"
        ))
        .bind(principal)
        .fetch_one(&self.pool)
        .await?)
    }

    /// The files `principal` uploaded that are stored and readable
    /// (`ready`; not previews, which come with their file), oldest first:
    /// their bytes go in the export. Read them with [`Attachments::get`].
    ///
    /// # Errors
    /// The database failed.
    pub async fn uploaded_by(&self, principal: Uuid) -> Result<Vec<Uuid>, Error> {
        Ok(sqlx::query_scalar!(
            "SELECT id FROM media.attachments
             WHERE uploader_id = $1 AND state = 'ready' AND preview_of IS NULL
             ORDER BY id",
            principal
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// In the caller's transaction (their erasure, 14.2): every file
    /// `uploader` put up that isn't deleted yet (sent or not, pictures and
    /// previews too) is `deleted`, no download granted any more; where
    /// their bytes are, to delete them after the commit (else the sweep
    /// does).
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn erase_uploads_in(
        conn: &mut PgConnection,
        uploader: Uuid,
    ) -> Result<Vec<Sweepable>, Error> {
        let rows = sqlx::query!(
            "UPDATE media.attachments SET state = 'deleted', deleted_at = now()
             WHERE (uploader_id = $1
                    OR preview_of IN (SELECT id FROM media.attachments WHERE uploader_id = $1))
               AND state <> 'deleted'
             RETURNING id, object_key",
            uploader,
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
}
