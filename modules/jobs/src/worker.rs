//! A queue's worker on one node: a kernel long-lived task that claims due
//! jobs up to its concurrency (and rate), runs each as its own Tokio task
//! in a `JoinSet`, and extends their leases while they run.
//!
//! Each attempt runs inside `kizuna_kernel::handler::run` (a panic is a
//! failed attempt, never a crashed worker) and its kind's timeout. If the
//! worker itself is rebuilt, its running jobs are dropped with it; their
//! leases run out and the upkeep rescues them.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use kizuna_kernel::{LongLived, Pace};
use tokio::sync::Notify;
use tokio::task::{self, JoinSet};
use tokio::time::Instant;
use uuid::Uuid;

use crate::kind::{Kind, Queue};
use crate::store::{self, Claimed};
use crate::{Jobs, metrics};

/// How often a worker looks for due jobs when nothing woke it.
const POLL: Duration = Duration::from_secs(1);
/// How often running jobs' leases are extended.
const EXTEND_EVERY: Duration = Duration::from_secs(10);

/// One attempt of a job, as its handler gets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: Uuid,
    pub kind: &'static str,
    /// Its arguments (a JSON object of IDs).
    pub args: String,
    /// This attempt's number (1 is the first).
    pub attempt: i32,
    pub max_attempts: i32,
}

/// Why an attempt failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    /// Don't try again (retrying can't help).
    pub discard: bool,
}

impl Failure {
    /// Failed this time: try again after the backoff (until out of
    /// attempts).
    #[must_use]
    pub fn retry(message: impl std::fmt::Display) -> Self {
        Self {
            message: message.to_string(),
            discard: false,
        }
    }

    /// Failed for good: discard the job now.
    #[must_use]
    pub fn discard(message: impl std::fmt::Display) -> Self {
        Self {
            message: message.to_string(),
            discard: true,
        }
    }
}

/// What runs a kind's jobs.
pub type Handler =
    Arc<dyn Fn(Job) -> Pin<Box<dyn Future<Output = Result<(), Failure>> + Send>> + Send + Sync>;

/// The kinds this node runs, each with its handler. The app builds it.
#[derive(Clone, Default)]
pub struct Handlers {
    kinds: HashMap<&'static str, (Kind, Handler)>,
}

impl std::fmt::Debug for Handlers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.kinds.keys()).finish()
    }
}

impl Handlers {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `kind`'s jobs with `run`.
    #[must_use]
    pub fn on<F, Fut>(mut self, kind: Kind, run: F) -> Self
    where
        F: Fn(Job) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), Failure>> + Send + 'static,
    {
        let handler: Handler = Arc::new(move |job| Box::pin(run(job)));
        self.kinds.insert(kind.name, (kind, handler));
        self
    }

    /// The kind called `name`, with its handler.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&(Kind, Handler)> {
        self.kinds.get(name)
    }

    /// Every kind's name (metric attributes).
    #[must_use]
    pub fn kind_names(&self) -> Vec<&'static str> {
        self.kinds.keys().copied().collect()
    }

    /// Every queue a kind runs in.
    #[must_use]
    pub fn queue_names(&self) -> Vec<&'static str> {
        let mut queues: Vec<_> = self.kinds.values().map(|(k, _)| k.queue).collect();
        queues.sort_unstable();
        queues.dedup();
        queues
    }
}

/// A token bucket: at most `per_second` claims a second, bursting to one
/// second's worth.
#[derive(Debug, Clone, Copy)]
struct Bucket {
    per_second: f64,
    tokens: f64,
    at: Instant,
}

impl Bucket {
    fn new(per_second: f64, now: Instant) -> Self {
        let per_second = per_second.max(0.001);
        Self {
            per_second,
            tokens: per_second.max(1.0),
            at: now,
        }
    }

    fn refill(&mut self, now: Instant) {
        let gained = now.saturating_duration_since(self.at).as_secs_f64() * self.per_second;
        self.tokens = (self.tokens + gained).min(self.per_second.max(1.0));
        self.at = now;
    }

    /// Whole claims allowed now.
    fn available(&mut self, now: Instant) -> usize {
        self.refill(now);
        // Truncation intended: whole tokens only (never negative, small).
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = self.tokens.floor().max(0.0) as usize;
        whole
    }

    fn take(&mut self, n: usize) {
        #[allow(clippy::cast_precision_loss)] // n ≤ a queue's concurrency
        let n = n as f64;
        self.tokens = (self.tokens - n).max(0.0);
    }

    /// How long until the next whole token.
    fn wait(&self) -> Duration {
        Duration::from_secs_f64(((1.0 - self.tokens.fract()) / self.per_second).max(0.001))
    }
}

/// A queue's worker on this node.
pub struct Worker {
    jobs: Jobs,
    queue: Queue,
    handlers: Arc<Handlers>,
    wake: Arc<Notify>,
    running: JoinSet<()>,
    ids: HashMap<task::Id, Uuid>,
    bucket: Option<Bucket>,
    extended_at: Instant,
}

impl Worker {
    pub(crate) fn new(jobs: Jobs, queue: Queue, handlers: Arc<Handlers>) -> Self {
        let wake = jobs.waker(queue.name);
        let now = Instant::now();
        Self {
            jobs,
            queue,
            handlers,
            wake,
            running: JoinSet::new(),
            ids: HashMap::new(),
            bucket: queue.per_second.map(|r| Bucket::new(r, now)),
            extended_at: now,
        }
    }

    /// Jobs running now.
    #[must_use]
    pub fn running(&self) -> usize {
        self.ids.len()
    }

    fn finished(&mut self, done: Result<(task::Id, ()), task::JoinError>) {
        let id = match done {
            Ok((id, ())) => id,
            Err(e) => e.id(),
        };
        self.ids.remove(&id);
    }

    fn reap(&mut self) {
        while let Some(done) = self.running.try_join_next_with_id() {
            self.finished(done);
        }
    }

    async fn extend(&mut self) {
        self.extended_at = Instant::now();
        if self.ids.is_empty() {
            return;
        }
        let ids: Vec<Uuid> = self.ids.values().copied().collect();
        if let Err(e) = store::extend(self.jobs.pool(), &ids, self.jobs.node()).await {
            tracing::warn!(queue = self.queue.name, error = %e, "jobs: couldn't extend leases");
        }
    }

    fn spawn(&mut self, claimed: Claimed) {
        let queue = self.queue.name;
        let pool = self.jobs.pool().clone();
        let handler = self.handlers.get(&claimed.kind).cloned();
        let job_id = claimed.id;
        let handle = self.running.spawn(attempt(pool, queue, claimed, handler));
        self.ids.insert(handle.id(), job_id);
    }

    /// Claims what it may and starts it; how many it started and whether it
    /// filled every free slot.
    async fn claim(&mut self) -> Result<(usize, bool), crate::Error> {
        let free = self.queue.concurrency.saturating_sub(self.ids.len());
        let allowed = match &mut self.bucket {
            Some(bucket) => bucket.available(Instant::now()).min(free),
            None => free,
        };
        if allowed == 0 {
            return Ok((0, false));
        }
        let limit = i64::try_from(allowed).unwrap_or(i64::MAX);
        let claimed =
            store::claim(self.jobs.pool(), self.queue.name, limit, self.jobs.node()).await?;
        let n = claimed.len();
        if let Some(bucket) = &mut self.bucket {
            bucket.take(n);
        }
        for job in claimed {
            self.spawn(job);
        }
        Ok((n, n == allowed))
    }

    /// One turn: start what is due, then wait for a wake-up, a free slot or
    /// the next poll. For tests and the kernel.
    pub async fn turn(&mut self) -> Pace {
        self.reap();
        if self.extended_at.elapsed() >= EXTEND_EVERY {
            self.extend().await;
        }
        match self.claim().await {
            Ok((n, true)) if n > 0 && self.ids.len() < self.queue.concurrency => {
                return Pace::Now;
            }
            Ok(_) => {}
            Err(e) => {
                tracing::warn!(queue = self.queue.name, error = %e, "jobs: couldn't claim; will retry");
                return Pace::After(POLL);
            }
        }
        let mut wait = POLL.min(EXTEND_EVERY.saturating_sub(self.extended_at.elapsed()));
        if let Some(bucket) = &self.bucket
            && self.ids.len() < self.queue.concurrency
        {
            wait = wait.min(bucket.wait());
        }
        tokio::select! {
            () = self.wake.notified() => {}
            Some(done) = self.running.join_next_with_id(), if !self.running.is_empty() => {
                self.finished(done);
            }
            () = tokio::time::sleep(wait) => {}
        }
        Pace::Now
    }
}

impl LongLived for Worker {
    async fn step(&mut self) -> Pace {
        self.turn().await
    }
}

/// Runs one attempt and records how it ended.
async fn attempt(
    pool: sqlx::PgPool,
    queue: &'static str,
    claimed: Claimed,
    handler: Option<(Kind, Handler)>,
) {
    metrics::lag(queue, claimed.lag_ms);
    let started = Instant::now();
    let (kind_name, result) = match handler {
        None => (
            "other",
            Err(Failure::retry(format!(
                "no handler for kind {} on this node",
                claimed.kind
            ))),
        ),
        Some((kind, run)) => {
            let job = Job {
                id: claimed.id,
                kind: kind.name,
                args: claimed.args.clone(),
                attempt: claimed.attempt,
                max_attempts: claimed.max_attempts,
            };
            let result = match tokio::time::timeout(
                kind.timeout,
                kizuna_kernel::handler::run(kind.name, run(job)),
            )
            .await
            {
                Err(_) => Err(Failure::retry(format!(
                    "timed out after {} ms",
                    kind.timeout.as_millis()
                ))),
                Ok(Err(panicked)) => Err(Failure::retry(format!("panicked: {}", panicked.0))),
                Ok(Ok(result)) => result,
            };
            (kind.name, result)
        }
    };
    metrics::duration(queue, kind_name, started.elapsed());
    let outcome = match result {
        Ok(()) => store::complete(&pool, claimed.id, claimed.attempt)
            .await
            .map(|done| if done { "completed" } else { "cancelled" }),
        Err(failure) => {
            tracing::warn!(
                queue,
                kind = kind_name,
                job = %claimed.id,
                attempt = claimed.attempt,
                error = %failure.message,
                "job attempt failed"
            );
            let retry_in = store::backoff(claimed.attempt, fastrand::f64());
            store::fail(
                &pool,
                claimed.id,
                claimed.attempt,
                &failure.message,
                retry_in,
                failure.discard,
            )
            .await
            .map(|state| match state.as_deref() {
                Some("available") => "retried",
                Some(_) => "discarded",
                None => "cancelled",
            })
        }
    };
    match outcome {
        Ok(outcome) => metrics::finished(queue, kind_name, outcome),
        // The lease runs out and the upkeep rescues it: it runs again.
        Err(e) => tracing::warn!(
            queue,
            job = %claimed.id,
            error = %e,
            "jobs: couldn't record how an attempt ended; it will be rescued"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_bucket_allows_its_rate_and_a_one_second_burst() {
        let start = Instant::now();
        let mut b = Bucket::new(2.0, start);
        assert_eq!(b.available(start), 2);
        b.take(2);
        assert_eq!(b.available(start), 0);
        assert_eq!(b.wait(), Duration::from_millis(500));
        assert_eq!(b.available(start + Duration::from_millis(500)), 1);
        // Never more than a second's worth.
        assert_eq!(b.available(start + Duration::from_secs(60)), 2);
        let mut slow = Bucket::new(0.5, start);
        assert_eq!(slow.available(start), 1);
        slow.take(1);
        assert_eq!(slow.available(start + Duration::from_secs(1)), 0);
        assert_eq!(slow.available(start + Duration::from_secs(2)), 1);
    }

    #[test]
    fn handlers_list_their_kinds_and_queues() {
        let a = Kind {
            name: "a.one",
            queue: "default",
            max_attempts: 3,
            timeout: Duration::from_secs(1),
            priority: 0,
        };
        let b = Kind {
            name: "b.two",
            queue: "media",
            ..a
        };
        let h = Handlers::new()
            .on(a, |_| async { Ok(()) })
            .on(b, |_| async { Err(Failure::discard("no")) });
        let mut kinds = h.kind_names();
        kinds.sort_unstable();
        assert_eq!(kinds, ["a.one", "b.two"]);
        assert_eq!(h.queue_names(), ["default", "media"]);
        assert!(h.get("a.one").is_some() && h.get("c").is_none());
        assert!(!Failure::retry("x").discard);
    }
}
