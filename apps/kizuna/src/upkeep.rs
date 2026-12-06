//! Upkeep as kernel tasks: the channel event log's daily partitions
//! (slice 2.4, ADR 035), the inbox's and the audit log's monthly ones
//! (13.1, 3.5), the sweep of unsent files (11.1), and the workspaces'
//! daily activity counts (4.6).
//! The partition loops make partitions ahead and drop expired ones through
//! their module's SECURITY DEFINER function, hourly; rows in a default
//! partition mean a period was missed, and are said loudly.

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

/// The audit log (slice 3.5): next month's partition always exists.
/// Nothing is dropped (kept 6 years; archiving is 14.3).
pub struct AuditEventsLoop(pub sqlx::PgPool);

impl LongLived for AuditEventsLoop {
    async fn step(&mut self) -> Pace {
        match kizuna_module_audit::maintain(&self.0).await {
            Ok(m) => report("audit events", (m.made, 0, m.in_default)),
            Err(err) => tracing::warn!(error = %err, "audit partition upkeep failed"),
        }
        Pace::After(INTERVAL)
    }
}

/// Files (slice 11.1): unsent ones go a day after they were begun, with
/// their bytes, and expired download grants; a batch at a time, hourly
/// (sooner while batches come back full). Every node may run it: rows
/// are taken with `SKIP LOCKED`.
pub struct FilesLoop(pub crate::workspaces::Workspaces);

/// Files swept per batch.
const FILES_BATCH: i64 = 500;

impl LongLived for FilesLoop {
    async fn step(&mut self) -> Pace {
        match self.0.sweep_files(FILES_BATCH).await {
            Ok(n) => {
                if n > 0 {
                    tracing::info!(swept = n, "unsent files swept");
                }
                if i64::try_from(n).unwrap_or(i64::MAX) >= FILES_BATCH {
                    return Pace::After(Duration::from_secs(1));
                }
            }
            Err(err) => tracing::warn!(error = %err, "file sweep failed"),
        }
        Pace::After(INTERVAL)
    }
}

/// Daily activity (slice 4.6): counts the channel event log into the
/// workspaces' daily message counts a settled step at a time, every minute
/// (every second while catching up). Every node may run it; one counts at
/// a time.
pub struct ActivityLoop(pub sqlx::PgPool);

impl LongLived for ActivityLoop {
    async fn step(&mut self) -> Pace {
        match kizuna_module_messaging::activity::count_step(&self.0).await {
            Ok(c) => {
                if c.messages > 0 {
                    tracing::debug!(messages = c.messages, "activity counted");
                }
                if c.behind {
                    return Pace::After(Duration::from_secs(1));
                }
            }
            Err(err) => tracing::warn!(error = %err, "activity counting failed"),
        }
        Pace::After(Duration::from_secs(60))
    }
}
