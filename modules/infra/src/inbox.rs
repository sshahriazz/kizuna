//! The inbox (slice 2.5; docs/03 §5.12 and §9.3): a JetStream consumer
//! that writes to Postgres records each event it handles in the same
//! transaction, so a redelivery (at-least-once) changes nothing.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::Error;

/// Inbox rows are kept this long: far past any redelivery.
pub const INBOX_DAYS: i32 = 7;

/// The inbox, on a pool (for its prune).
#[derive(Clone)]
pub struct Inbox {
    pool: PgPool,
}

impl Inbox {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// In the consumer's transaction (`conn`): whether `consumer` meets
    /// `event` for the first time (then it is recorded); `false`: handled
    /// before, skip it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn first_in(
        conn: &mut PgConnection,
        consumer: &str,
        event: Uuid,
    ) -> Result<bool, Error> {
        Ok(sqlx::query_scalar!(
            r#"INSERT INTO infra.inbox (consumer, event_id) VALUES ($1, $2)
               ON CONFLICT DO NOTHING RETURNING true AS "new!""#,
            consumer,
            event
        )
        .fetch_optional(conn)
        .await?
        .is_some())
    }

    /// Deletes up to `limit` rows older than [`INBOX_DAYS`]; how many.
    ///
    /// # Errors
    /// The database failed.
    pub async fn prune(&self, limit: i64) -> Result<u64, Error> {
        let done = sqlx::query!(
            "DELETE FROM infra.inbox WHERE (consumer, event_id) IN (
               SELECT consumer, event_id FROM infra.inbox
               WHERE processed_at < now() - make_interval(days => $1)
               ORDER BY processed_at LIMIT $2)",
            INBOX_DAYS,
            limit
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}
