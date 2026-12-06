//! Download grants (`media.authorize_downloads`): a token, kept as its
//! SHA-256, for the files a person could see when they asked; good for
//! any number of reads until it expires. In Postgres, so any node serves
//! the download; expired grants go with the sweep.

use uuid::Uuid;

use crate::{Attachments, Error};

impl Attachments {
    /// Records a grant of `ids` to `principal`, for `secs`.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn grant(
        &self,
        token_sha256: &[u8],
        principal: Uuid,
        ids: &[Uuid],
        secs: i64,
    ) -> Result<(), Error> {
        sqlx::query!(
            "INSERT INTO media.download_grants
               (token_sha256, principal_id, attachment_ids, expires_at)
             VALUES ($1, $2, $3, now() + $4::bigint * interval '1 second')",
            token_sha256,
            principal,
            ids,
            secs,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Whether the token (by hash) grants `id` now.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn granted(&self, token_sha256: &[u8], id: Uuid) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                 SELECT 1 FROM media.download_grants
                 WHERE token_sha256 = $1 AND $2 = ANY(attachment_ids)
                   AND expires_at > now()) AS "granted!""#,
            token_sha256,
            id,
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// Deletes up to `limit` expired grants; the answer is how many.
    ///
    /// # Errors
    /// `Database` when Postgres fails.
    pub async fn sweep_grants(&self, limit: i64) -> Result<u64, Error> {
        Ok(sqlx::query!(
            "DELETE FROM media.download_grants
             WHERE token_sha256 IN (SELECT token_sha256 FROM media.download_grants
                                    WHERE expires_at <= now()
                                    ORDER BY expires_at LIMIT $1)",
            limit,
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
    }
}
