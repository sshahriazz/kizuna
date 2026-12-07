//! What a job is: its queue, its kind, and a new one to enqueue.

use std::time::Duration;

use uuid::Uuid;

/// A queue: the workers that run its jobs, on each node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Queue {
    /// `"default"`, … (a metric attribute: a name from code).
    pub name: &'static str,
    /// Jobs running at once on one node.
    pub concurrency: usize,
    /// At most this many jobs begun per second on one node (`None`:
    /// unlimited), with a burst of up to one second's worth.
    pub per_second: Option<f64>,
}

/// A kind of job: what runs it and how often it may be tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// `"<module>.<what>"` (a metric attribute: a name from code).
    pub name: &'static str,
    /// The queue it runs in.
    pub queue: &'static str,
    /// Attempts before it is discarded (at least 1).
    pub max_attempts: i32,
    /// How long one attempt may run; past it the attempt fails.
    pub timeout: Duration,
    /// Lower runs first (unless the job says otherwise).
    pub priority: i16,
}

/// When a new job may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// Now (as soon as a worker is free).
    Now,
    /// This long after the transaction began (Postgres's clock).
    After(Duration),
    /// At this time (ms since the epoch).
    At(i64),
}

/// A job to enqueue ([`crate::enqueue_in`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct New {
    pub(crate) kind: Kind,
    pub(crate) args: String,
    pub(crate) when: When,
    pub(crate) priority: i16,
    pub(crate) unique_key: Option<String>,
}

impl New {
    /// A job of `kind`, with no arguments, to run now.
    #[must_use]
    pub fn of(kind: Kind) -> Self {
        Self {
            kind,
            args: "{}".to_owned(),
            when: When::Now,
            priority: kind.priority,
            unique_key: None,
        }
    }

    /// Its arguments: a JSON object of **IDs only**, never plaintext user
    /// content (a scheduled message's body stays sealed in its own table).
    #[must_use]
    pub fn args(mut self, json: impl Into<String>) -> Self {
        self.args = json.into();
        self
    }

    /// Run it no sooner than `delay` from now.
    #[must_use]
    pub fn after(mut self, delay: Duration) -> Self {
        self.when = When::After(delay);
        self
    }

    /// Run it no sooner than `epoch_ms` (ms since the epoch).
    #[must_use]
    pub fn at_ms(mut self, epoch_ms: i64) -> Self {
        self.when = When::At(epoch_ms);
        self
    }

    /// Lower runs first.
    #[must_use]
    pub fn priority(mut self, priority: i16) -> Self {
        self.priority = priority;
        self
    }

    /// At most one pending job of its kind with `key` (enqueuing another
    /// gives `None`); also how [`crate::cancel_in`] and
    /// [`crate::reschedule_in`] find it.
    #[must_use]
    pub fn unique(mut self, key: impl Into<String>) -> Self {
        self.unique_key = Some(key.into());
        self
    }
}

/// A job that was enqueued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enqueued {
    pub id: Uuid,
    pub queue: &'static str,
    /// When it is due (ms since the epoch).
    pub run_at_ms: i64,
}
