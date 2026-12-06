//! Partition upkeep as kernel tasks: the channel event log's daily
//! partitions (slice 2.4, ADR 035) and the inbox's monthly ones (13.1).
//! Each makes partitions ahead and drops expired ones through its
//! module's SECURITY DEFINER function, hourly; rows in a default partition
//! mean a period was missed, and are said loudly.

use std::time::Duration;

use kizuna_kernel::{LongLived, Pace};

/// How often partitions are kept up.
const INTERVAL: Duration = Duration::from_secs(60 * 60);

/// What one upkeep did, for its log lines.
fn report(what: &str, (made, dropped, in_default): (i32, i32, i64)) {
    if in_default > 0 {
        tracing::warn!(
            rows = in_default,
            what,
            "rows landed in the default partition: a period had none"
        );
    }
    if made > 0 || dropped > 0 {
        tracing::info!(made, dropped, what, "partitions kept up");
    }
}

/// The channel event log (slice 2.4): tomorrow's partition always exists,
/// and nothing older than [`kizuna_module_messaging::events::KEEP_DAYS`]
/// stays.
pub struct ChannelEventsLoop(pub sqlx::PgPool);

impl LongLived for ChannelEventsLoop {
    async fn step(&mut self) -> Pace {
        use kizuna_module_messaging::events::{AHEAD_DAYS, KEEP_DAYS, maintain};
        match maintain(&self.0, KEEP_DAYS, AHEAD_DAYS).await {
            Ok(m) => report("channel events", (m.made, m.dropped, m.in_default)),
            Err(err) => tracing::warn!(error = %err, "channel event partition upkeep failed"),
        }
        Pace::After(INTERVAL)
    }
}

/// The inbox (slice 13.1): next month's partition always exists, and a
/// month wholly older than
/// [`kizuna_module_readstate::notifications::KEEP_DAYS`] goes.
pub struct NotificationsLoop(pub sqlx::PgPool);

impl LongLived for NotificationsLoop {
    async fn step(&mut self) -> Pace {
        use kizuna_module_readstate::notifications::{AHEAD_MONTHS, KEEP_DAYS, maintain};
        match maintain(&self.0, KEEP_DAYS, AHEAD_MONTHS).await {
            Ok(m) => report("notifications", (m.made, m.dropped, m.in_default)),
            Err(err) => tracing::warn!(error = %err, "notification partition upkeep failed"),
        }
        Pace::After(INTERVAL)
    }
}
