//! Alerts held through the do not disturb schedule, summarised when it
//! ends (follow-up of slice 13.3; docs/02 §9.50).
//!
//! - **Held, not stored:** inside the schedule no alert goes out
//!   ([`super::alerts`]); the inbox keeps every notification as before.
//! - **The end is noticed** by a durable cron job every minute
//!   ([`DND_ENDS`]) from `readstate.dnd_summaries` (one row per person
//!   whose schedule has a window: when holding began and when it ends,
//!   planned in the schedule's time zone), so a restart or a person who
//!   never reconnects doesn't lose it.
//! - **The summary** ([`Workspaces::dnd_summaries`]) is counted from what
//!   is still unread from the window, where the person can see and hasn't
//!   muted (or set to nothing) since: mentions and replies in workspace
//!   channels, reactions, and DMs with unread messages that came in it.
//!   Nothing: nothing sent. One `readstate.alert` of kind summary then
//!   goes to every session ([`crate::work`]); there is no push to phones
//!   yet (13.x mobile). Each window is summarised once: its row moves on
//!   before the alert goes (a crash in between loses the alert, which went
//!   to this node's connections only, and they went with it).

use std::time::Duration;

use kizuna_contract_readstate::{self as contract, AlertKind, AlertSummary};
use kizuna_module_jobs::{Cron, Kind};
use kizuna_module_readstate::DndEnded;
use uuid::Uuid;

use super::{Error, Workspaces, unavailable};

/// Summarises the do not disturb windows that ended (no arguments).
pub const DND_ENDS: Kind = Kind {
    name: "notifications.dnd_ends",
    queue: "default",
    max_attempts: 1,
    timeout: Duration::from_secs(60),
    priority: 0,
};

/// Every minute: windows end on whole minutes.
pub const DND_ENDS_CRON: Cron = Cron {
    name: "notifications.dnd_ends",
    every: Duration::from_secs(60),
    kind: DND_ENDS,
};

/// Windows summarised per run (the next run takes the rest).
const DUE_BATCH: i64 = 500;
/// The most channels a summary counts in.
const CHANNELS_MAX: i64 = 500;

fn count(n: i64) -> u32 {
    u32::try_from(n.max(0)).unwrap_or(u32::MAX)
}

impl Workspaces {
    /// The summaries of the windows that ended, each once, for the
    /// person's sessions: those that held nothing are moved on without
    /// one. A failure stops the run (logged) with what was done so far;
    /// the next run goes on from there.
    ///
    /// # Errors
    /// `Unavailable` when the windows due can't be read.
    pub async fn dnd_summaries(&self) -> Result<Vec<(Uuid, contract::Alert)>, Error> {
        let due = self
            .readstate
            .dnd_ends_due(DUE_BATCH)
            .await
            .map_err(unavailable)?;
        let mut out = Vec::new();
        for ended in due {
            match self.summarise(ended).await {
                Ok(Some(alert)) => out.push((ended.principal, alert)),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(error = %e, principal = %ended.principal, "a do not disturb summary failed: the next run tries again");
                    break;
                }
            }
        }
        Ok(out)
    }

    /// `ended`'s summary, if it held anything and wasn't done already;
    /// its window is moved on either way.
    async fn summarise(&self, ended: DndEnded) -> Result<Option<contract::Alert>, Error> {
        let summary = self.held(ended).await?;
        let moved = self
            .readstate
            .dnd_summarised(ended.principal, ended.due_ms)
            .await
            .map_err(unavailable)?;
        let empty = summary.mentions == 0 && summary.reactions == 0 && summary.direct_messages == 0;
        Ok((moved && !empty).then(|| contract::Alert {
            kind: AlertKind::Summary.into(),
            created_at_ms: ended.due_ms,
            summary: Some(summary),
            ..contract::Alert::default()
        }))
    }

    /// The schedule window each of `people` is in at `at_ms`, else their
    /// next, for presence (13.3: [`crate::gateway::presence::schedule`]);
    /// those without a schedule on aren't in the map.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn schedule_windows(
        &self,
        people: &[Uuid],
        at_ms: i64,
    ) -> Result<std::collections::HashMap<Uuid, kizuna_module_readstate::Window>, Error> {
        self.readstate
            .windows_among(people, at_ms)
            .await
            .map_err(unavailable)
    }

    /// What `ended`'s window held and is still unread, where the person
    /// can see and takes alerts now.
    pub(super) async fn held(&self, ended: DndEnded) -> Result<AlertSummary, Error> {
        let p = ended.principal;
        let window = (ended.from_ms, ended.due_ms);
        let held = self
            .readstate
            .held_between(p, window, CHANNELS_MAX)
            .await
            .map_err(unavailable)?;
        let dms = if ended.urgent {
            // Urgent bypass (13.3): DMs weren't held.
            Vec::new()
        } else {
            self.unread_dms(p, window).await?
        };
        let channels: Vec<Uuid> = held.iter().map(|h| h.channel).collect();
        let seen = self.can_see(p, &channels).await?;
        let mut places: Vec<(Uuid, Option<Uuid>)> =
            held.iter().map(|h| (h.channel, h.workspace)).collect();
        places.extend(dms.iter().map(|(d, _, _)| (d.channel, None)));
        let silenced = self
            .readstate
            .silenced_in(p, &places)
            .await
            .map_err(unavailable)?;
        let mut summary = AlertSummary {
            from_ms: ended.from_ms,
            to_ms: ended.due_ms,
            ..AlertSummary::default()
        };
        for (h, seen) in held.iter().zip(seen) {
            if !seen || silenced.contains(&h.channel) {
                continue;
            }
            // A mention in a DM is counted as the DM.
            if h.workspace.is_some() {
                summary.mentions += count(h.mentions);
            }
            summary.reactions += count(h.reactions);
        }
        summary.direct_messages = count(
            dms.iter()
                .filter(|(d, _, _)| !silenced.contains(&d.channel))
                .count()
                .try_into()
                .unwrap_or(i64::MAX),
        );
        Ok(summary)
    }
}

#[cfg(test)]
#[path = "dnd_summary_tests.rs"]
pub(super) mod tests;
