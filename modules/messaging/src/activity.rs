//! Daily activity per workspace (slice 4.6; Overview's "Messages this
//! week"): messages posted each UTC day, counted from the channel event log
//! in the background, never on the send path.
//!
//! - **A step** ([`count_step`]) takes the next stretch of the log, at most
//!   [`STEP`] long and ending [`SETTLE`] ago, and adds what it holds to the
//!   daily counts, all in one transaction with the mark of how far it got
//!   (`activity_counted`). A send's transaction is short (the app's
//!   statements stop at 2 s, idle transactions at 5 s), so by the time a
//!   stretch has settled every event in it has committed: nothing is
//!   counted twice or missed.
//! - **What counts:** new messages and replies in a workspace (threads
//!   included), not system messages; a message deleted later still counts
//!   (it was posted). DMs aren't any workspace's.
//! - **One node at a time:** the mark's row is taken with `SKIP LOCKED`, so
//!   other nodes skip the step instead of waiting.
//! - Days older than [`KEEP_DAYS`] go as the counting moves on.

use std::time::Duration;

use sqlx::PgPool;
use uuid::Uuid;

use crate::{Error, EventKind};

/// How far behind now a step stops: every transaction that wrote before
/// then has ended.
pub const SETTLE: Duration = Duration::from_secs(60);
/// The longest stretch one step counts (keeps a step well under the
/// statement timeout when catching up).
pub const STEP: Duration = Duration::from_secs(10 * 60);
/// Daily counts kept, in days.
pub const KEEP_DAYS: i32 = 35;

/// What a step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counted {
    /// Messages added to the counts.
    pub messages: i64,
    /// More has settled than one step takes: step again soon.
    pub behind: bool,
    /// Another node was counting: nothing done.
    pub skipped: bool,
}

/// Seconds as Postgres wants them.
fn secs(d: Duration) -> f64 {
    d.as_secs_f64()
}

/// Counts the next stretch of the event log into the daily counts.
///
/// # Errors
/// The database failed (nothing is counted then; the next step tries the
/// same stretch).
pub async fn count_step(pool: &PgPool) -> Result<Counted, Error> {
    let mut tx = pool.begin().await?;
    let Some(mark) = sqlx::query!(
        r#"SELECT counted_to::text AS "from!",
                  least(counted_to + make_interval(secs => $1),
                        now() - make_interval(secs => $2))::text AS "upto!",
                  counted_to + make_interval(secs => $1) < now() - make_interval(secs => $2)
                    AS "behind!"
           FROM messaging.activity_counted FOR UPDATE SKIP LOCKED"#,
        secs(STEP),
        secs(SETTLE)
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(Counted {
            messages: 0,
            behind: false,
            skipped: true,
        });
    };
    let counted = sqlx::query_scalar!(
        r#"WITH counts AS (
             SELECT h.workspace_id, (e.created_at AT TIME ZONE 'UTC')::date AS day,
                    count(*) AS n
             FROM messaging.channel_events e
             JOIN messaging.channel_heads h ON h.channel_id = e.channel_id
             JOIN messaging.messages m ON m.channel_id = e.channel_id AND m.seq = e.seq
             WHERE e.created_at >= $1::text::timestamptz AND e.created_at < $2::text::timestamptz
               AND e.kind = $3 AND h.workspace_id IS NOT NULL AND m.kind <> 2
             GROUP BY 1, 2
           ),
           added AS (
             INSERT INTO messaging.workspace_activity_daily AS d (workspace_id, day, messages)
             SELECT workspace_id, day, n FROM counts
             ON CONFLICT (workspace_id, day) DO UPDATE SET messages = d.messages + EXCLUDED.messages
           )
           SELECT coalesce(sum(n), 0)::bigint AS "n!" FROM counts"#,
        mark.from,
        mark.upto,
        EventKind::Created.as_db()
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE messaging.activity_counted SET counted_to = greatest(counted_to, $1::text::timestamptz)",
        mark.upto
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM messaging.workspace_activity_daily
         WHERE day < (now() AT TIME ZONE 'UTC')::date - $1::int",
        KEEP_DAYS
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Counted {
        messages: counted,
        behind: mark.behind,
        skipped: false,
    })
}

/// Messages posted in `workspace` over the last `days` UTC days (today
/// included), and how far the counting has got (Unix ms). One statement on
/// the primary key.
///
/// # Errors
/// The database failed.
pub async fn messages_in(pool: &PgPool, workspace: Uuid, days: i32) -> Result<(i64, i64), Error> {
    let row = sqlx::query!(
        r#"SELECT (SELECT coalesce(sum(messages), 0)::bigint
                   FROM messaging.workspace_activity_daily
                   WHERE workspace_id = $1
                     AND day > (now() AT TIME ZONE 'UTC')::date - $2::int) AS "messages!",
                  (SELECT (extract(epoch FROM counted_to) * 1000)::bigint
                   FROM messaging.activity_counted) AS "as_of_ms!""#,
        workspace,
        days
    )
    .fetch_one(pool)
    .await?;
    Ok((row.messages, row.as_of_ms))
}
