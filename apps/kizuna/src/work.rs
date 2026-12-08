//! Durable jobs on this node (slice 2.7, docs/02 §7): its queues, the kinds
//! it runs with their handlers, the cron entries, and their supervised
//! tasks (`jobs.<queue>` per queue, `jobs.upkeep`).
//!
//! Queues and kinds are added with their first consumer; the concurrency
//! values are per node (cluster-wide limits wait for clustering, 15.5).
//!
//! Slice 7.5 adds the messaging kinds: a saved message's reminder, a
//! scheduled message's send, and the sweep that fails those whose job gave
//! up ([`Live`]). Their handlers do the work through
//! the workspaces (idempotent: a repeat finds it done) and then tell the
//! connections here, as a command would.
//!
//! Slice 13.4 adds the email digest: the run that finds those due, and one
//! job per person that sends theirs ([`crate::workspaces::Workspaces::send_digest`]).
//!
//! The follow-up of 13.3 adds the do not disturb summaries: every minute,
//! one alert to the sessions of each person whose schedule's window ended
//! with something held ([`crate::workspaces::Workspaces::dnd_summaries`]).
//!
//! Slice 14.1 adds the data export: one job per request on a queue of its
//! own (one at a time per node: it reads a person's whole history and
//! files), and the hourly sweep of expired archives. Both tell the person's
//! sessions here (`compliance.data_request_updated`).
//!
//! The follow-up of 12.2 adds the search backfills (the catch-up and the
//! reindex) on a `maintenance` queue of their own, one job at a time per
//! node ([`crate::workspaces::Workspaces::backfill_step`]).
//!
//! Slice 14.2 adds the account erasure: one job per request, queued to run
//! when its grace period ends ([`crate::workspaces::Workspaces::run_erasure`]).

use std::sync::Arc;

use kizuna_contract_compliance::DATA_REQUEST_UPDATED;
use kizuna_contract_messaging::{Message as _, saved, scheduled};
use kizuna_kernel::{Kernel, TaskSpec};
use kizuna_module_jobs::{
    Cron, Failure, HEARTBEAT, HEARTBEAT_CRON, Handlers, Job, Jobs, Kind, Queue,
};
use uuid::Uuid;

use crate::gateway::channels::{self, Here};
use crate::gateway::presence::Presence;
use crate::gateway::registry::{Push, Sessions};
use crate::workspaces::{
    DATA_EXPORT, DIGESTS_DUE, DIGESTS_DUE_CRON, DND_ENDS, DND_ENDS_CRON, EMAIL_DIGEST,
    ERASE_ACCOUNT, EXPORTS_SWEEP, EXPORTS_SWEEP_CRON, ErasureRun, LINK_CARDS, REMINDER, Ran,
    ReminderArgs, SEARCH_CATCH_UP, SEARCH_REINDEX, SEND_SCHEDULED, SWEEP_SCHEDULED,
    SWEEP_SCHEDULED_CRON, Workspaces, digest_job_of, erase_job_of, export_job_of, job_id_of,
    link_cards_job_of,
};

/// Scheduled messages, reminders, sweeps, digests, the heartbeat: short,
/// IO-bound.
pub const DEFAULT: Queue = Queue {
    name: "default",
    concurrency: 4,
    per_second: None,
};

/// Link cards (11.3): outside fetches, slow at worst (seconds each), kept
/// apart so they never hold up the default queue.
pub const LINKS: Queue = Queue {
    name: "links",
    concurrency: 2,
    per_second: None,
};

/// Data exports (14.1): long (a person's whole history and files), one at
/// a time, apart from everything else.
pub const EXPORTS: Queue = Queue {
    name: "exports",
    concurrency: 1,
    per_second: None,
};

/// Backfills (the search catch-up and reindex): long walks in short
/// steps, one at a time, so live work always has the rest of the box.
pub const MAINTENANCE: Queue = Queue {
    name: "maintenance",
    concurrency: 1,
    per_second: None,
};

/// Every queue this node works, with its task's name.
const QUEUES: [(&str, Queue); 4] = [
    ("jobs.default", DEFAULT),
    ("jobs.links", LINKS),
    ("jobs.exports", EXPORTS),
    ("jobs.maintenance", MAINTENANCE),
];

/// The recurring jobs.
const CRON: [Cron; 5] = [
    HEARTBEAT_CRON,
    SWEEP_SCHEDULED_CRON,
    DIGESTS_DUE_CRON,
    DND_ENDS_CRON,
    EXPORTS_SWEEP_CRON,
];

/// This node's name on the jobs it runs (`locked_by`): its host and
/// process, so a restarted node is told apart from the one that stopped.
#[must_use]
pub fn node_name() -> String {
    let host = std::env::var("HOSTNAME")
        .ok()
        .filter(|h| !h.is_empty() && h.len() <= 64)
        .unwrap_or_else(|| "kizuna".to_owned());
    format!("{host}:{}", std::process::id())
}

/// What the messaging jobs work with: the workspaces, and the
/// connections here to tell.
#[derive(Clone)]
pub struct Live {
    pub workspaces: Workspaces,
    pub sessions: Sessions,
    pub presence: Presence,
}

impl Live {
    fn here(&self) -> Here<'_> {
        Here {
            sessions: &self.sessions,
            workspaces: &self.workspaces,
            presence: &self.presence,
        }
    }

    /// Tells every session of `person` (`kind`, `payload`).
    fn tell(&self, person: Uuid, kind: &'static str, payload: Vec<u8>) {
        self.sessions
            .push_to(person, Uuid::nil(), &Push::new(kind, payload));
    }

    /// `messaging.saved_reminder`: marks it gone off once, and tells the
    /// person's sessions.
    async fn remind(self, job: Job) -> Result<(), Failure> {
        let Some(args) = ReminderArgs::from_json(&job.args) else {
            return Err(Failure::discard("arguments aren't a reminder's"));
        };
        match self.workspaces.remind(&args).await {
            Ok(Some(reminded)) => {
                self.tell(
                    reminded.principal,
                    saved::SAVED_UPDATED,
                    reminded.event.encode_to_vec(),
                );
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => Err(Failure::retry(e)),
        }
    }

    /// `messaging.send_scheduled`: sends it once, delivers it, and tells
    /// its author's sessions.
    async fn send(self, job: Job) -> Result<(), Failure> {
        let Some(id) = job_id_of(&job.args) else {
            return Err(Failure::discard("arguments aren't a scheduled message's"));
        };
        let last = job.attempt >= job.max_attempts;
        match self.workspaces.send_scheduled(id, last).await {
            Ok(Ran::Sent {
                posted,
                author,
                event,
            }) => {
                channels::deliver(self.here(), &posted).await;
                self.tell(author, scheduled::SCHEDULED_UPDATED, event.encode_to_vec());
                Ok(())
            }
            Ok(Ran::Failed { author, event }) => {
                self.tell(author, scheduled::SCHEDULED_UPDATED, event.encode_to_vec());
                Ok(())
            }
            Ok(Ran::Nothing) => Ok(()),
            Err(e) => Err(Failure::retry(e)),
        }
    }

    /// `messaging.sweep_scheduled`: fails the waiting messages whose job
    /// gave up, and tells each author's sessions.
    async fn sweep(self, _job: Job) -> Result<(), Failure> {
        let failed = self
            .workspaces
            .sweep_scheduled()
            .await
            .map_err(Failure::retry)?;
        for (author, event) in failed {
            self.tell(author, scheduled::SCHEDULED_UPDATED, event.encode_to_vec());
        }
        Ok(())
    }

    /// `messaging.link_cards`: makes a message's cards and tells its
    /// channel's subscribers if they changed.
    async fn link_cards(self, job: Job) -> Result<(), Failure> {
        let Some((channel, message)) = link_cards_job_of(&job.args) else {
            return Err(Failure::discard("arguments aren't a message's"));
        };
        match self.workspaces.make_link_cards(channel, message).await {
            Ok(Some(changed)) => {
                channels::deliver_link_cards(self.here(), &changed).await;
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => Err(Failure::retry(e)),
        }
    }

    /// `notifications.digests_due`: a job for each digest due.
    async fn digests_due(self, _job: Job) -> Result<(), Failure> {
        self.workspaces
            .queue_digests()
            .await
            .map(|_| ())
            .map_err(Failure::retry)
    }

    /// `notifications.dnd_ends`: a summary to each person whose do not
    /// disturb window ended with something held (not if they chose do not
    /// disturb themselves since).
    async fn dnd_ends(self, _job: Job) -> Result<(), Failure> {
        let summaries = self
            .workspaces
            .dnd_summaries()
            .await
            .map_err(Failure::retry)?;
        for (person, alert) in &summaries {
            self.here().alert(*person, alert);
        }
        Ok(())
    }

    /// `notifications.email_digest`: one person's digest.
    async fn email_digest(self, job: Job) -> Result<(), Failure> {
        let Some((principal, due_ms)) = digest_job_of(&job.args) else {
            return Err(Failure::discard("arguments aren't a digest's"));
        };
        self.workspaces
            .send_digest(principal, due_ms)
            .await
            .map(|_| ())
            .map_err(Failure::retry)
    }
}

impl Live {
    /// `compliance.data_export`: builds one person's export and tells
    /// their sessions when it is ready (or failed for good).
    async fn data_export(self, job: Job) -> Result<(), Failure> {
        let Some(id) = export_job_of(&job.args) else {
            return Err(Failure::discard("arguments aren't an export's"));
        };
        let last = job.attempt >= job.max_attempts;
        match self.workspaces.make_export(id, last).await {
            Ok(Some((person, request))) => {
                self.tell(person, DATA_REQUEST_UPDATED, request.encode_to_vec());
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => Err(Failure::retry(e)),
        }
    }

    /// `compliance.erase_account`: carries out one person's erasure once
    /// its grace period is over (their sessions close as it commits).
    async fn erase_account(self, job: Job) -> Result<(), Failure> {
        let Some(id) = erase_job_of(&job.args) else {
            return Err(Failure::discard("arguments aren't an erasure's"));
        };
        let last = job.attempt >= job.max_attempts;
        match self.workspaces.run_erasure(id, last).await {
            // Stopped: they own workspaces others are in; their sessions
            // see the request failed.
            Ok(Some(ErasureRun::Refused {
                principal, request, ..
            })) => {
                self.tell(principal, DATA_REQUEST_UPDATED, request.encode_to_vec());
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(e) if last => {
                tracing::error!(request = %id, error = %e, "an account erasure gave up: retry its job");
                Err(Failure::retry(e))
            }
            Err(e) => Err(Failure::retry(e)),
        }
    }

    /// `compliance.exports_sweep`: counts the overdue erasures (for their
    /// alert), deletes expired archives and tells their owners' sessions.
    async fn exports_sweep(self, _job: Job) -> Result<(), Failure> {
        self.workspaces.count_overdue_erasures().await;
        let expired = self
            .workspaces
            .sweep_exports()
            .await
            .map_err(Failure::retry)?;
        for (person, request) in expired {
            self.tell(person, DATA_REQUEST_UPDATED, request.encode_to_vec());
        }
        Ok(())
    }
}

impl Live {
    /// `search.reindex` / `search.catch_up`: one step of the backfill.
    async fn backfill(self, kind: Kind, job: Job) -> Result<(), Failure> {
        self.workspaces
            .backfill_step(kind, &job.args)
            .await
            .map(|_| ())
            .map_err(Failure::retry)
    }
}

/// The kinds this node runs, each with its handler.
#[must_use]
pub fn handlers(live: &Live) -> Handlers {
    let (reminding, sending, sweeping, carding) =
        (live.clone(), live.clone(), live.clone(), live.clone());
    let (finding, digesting, summing) = (live.clone(), live.clone(), live.clone());
    let (exporting, expiring, erasing) = (live.clone(), live.clone(), live.clone());
    let (reindexing, catching_up) = (live.clone(), live.clone());
    Handlers::new()
        .on(HEARTBEAT, kizuna_module_jobs::heartbeat)
        .on(REMINDER, move |job| reminding.clone().remind(job))
        .on(SEND_SCHEDULED, move |job| sending.clone().send(job))
        .on(SWEEP_SCHEDULED, move |job| sweeping.clone().sweep(job))
        .on(LINK_CARDS, move |job| carding.clone().link_cards(job))
        .on(DIGESTS_DUE, move |job| finding.clone().digests_due(job))
        .on(EMAIL_DIGEST, move |job| digesting.clone().email_digest(job))
        .on(DND_ENDS, move |job| summing.clone().dnd_ends(job))
        .on(DATA_EXPORT, move |job| exporting.clone().data_export(job))
        .on(EXPORTS_SWEEP, move |job| {
            expiring.clone().exports_sweep(job)
        })
        .on(ERASE_ACCOUNT, move |job| erasing.clone().erase_account(job))
        .on(SEARCH_REINDEX, move |job| {
            reindexing.clone().backfill(SEARCH_REINDEX, job)
        })
        .on(SEARCH_CATCH_UP, move |job| {
            catching_up.clone().backfill(SEARCH_CATCH_UP, job)
        })
}

/// Starts a worker per queue and the upkeep, supervised.
pub async fn start(kernel: &Kernel, jobs: &Jobs, handlers: Handlers) {
    let handlers = Arc::new(handlers);
    for (task, queue) in QUEUES {
        let (jobs, handlers) = (jobs.clone(), handlers.clone());
        kernel
            .supervise(TaskSpec::new(task), move || {
                jobs.worker(queue, handlers.clone())
            })
            .await;
    }
    let (jobs, handlers) = (jobs.clone(), handlers.clone());
    kernel
        .supervise(TaskSpec::new("jobs.upkeep"), move || {
            jobs.upkeep(handlers.clone(), CRON.to_vec())
        })
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds [`handlers`] runs.
    const KINDS: [kizuna_module_jobs::Kind; 13] = [
        HEARTBEAT,
        REMINDER,
        SEND_SCHEDULED,
        SWEEP_SCHEDULED,
        LINK_CARDS,
        DIGESTS_DUE,
        EMAIL_DIGEST,
        DATA_EXPORT,
        EXPORTS_SWEEP,
        ERASE_ACCOUNT,
        SEARCH_REINDEX,
        SEARCH_CATCH_UP,
        DND_ENDS,
    ];

    #[test]
    fn every_kind_runs_in_a_queue_this_node_works() {
        let worked: Vec<_> = QUEUES.iter().map(|(_, q)| q.name).collect();
        for kind in KINDS {
            assert!(worked.contains(&kind.queue), "no worker for {}", kind.name);
        }
        for (task, queue) in QUEUES {
            assert_eq!(task, format!("jobs.{}", queue.name));
        }
        for entry in CRON {
            assert!(KINDS.iter().any(|k| k.name == entry.kind.name));
        }
        assert!(node_name().contains(':'));
    }
}
