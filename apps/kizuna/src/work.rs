//! Durable jobs on this node (slice 2.7, docs/02 §7): its queues, the kinds
//! it runs with their handlers, the cron entries, and their supervised
//! tasks (`jobs.<queue>` per queue, `jobs.upkeep`).
//!
//! Queues and kinds are added with their first consumer; the concurrency
//! values are per node (cluster-wide limits wait for clustering, 15.5).

use std::sync::Arc;

use kizuna_kernel::{Kernel, TaskSpec};
use kizuna_module_jobs::{Cron, HEARTBEAT, HEARTBEAT_CRON, Handlers, Jobs, Queue};

/// Scheduled messages, reminders, the heartbeat: short, IO-bound.
pub const DEFAULT: Queue = Queue {
    name: "default",
    concurrency: 4,
    per_second: None,
};

/// Every queue this node works, with its task's name.
const QUEUES: [(&str, Queue); 1] = [("jobs.default", DEFAULT)];

/// The recurring jobs.
const CRON: [Cron; 1] = [HEARTBEAT_CRON];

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

/// The kinds this node runs, each with its handler.
#[must_use]
pub fn handlers() -> Handlers {
    Handlers::new().on(HEARTBEAT, kizuna_module_jobs::heartbeat)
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

    #[test]
    fn every_kind_runs_in_a_queue_this_node_works() {
        let worked: Vec<_> = QUEUES.iter().map(|(_, q)| q.name).collect();
        for queue in handlers().queue_names() {
            assert!(worked.contains(&queue), "no worker for queue {queue}");
        }
        for (task, queue) in QUEUES {
            assert_eq!(task, format!("jobs.{}", queue.name));
        }
        for entry in CRON {
            assert!(handlers().get(entry.kind.name).is_some());
        }
        assert!(node_name().contains(':'));
    }
}
