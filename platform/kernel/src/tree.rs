//! The kernel's live state: every long-lived task, queue, breaker and hub,
//! read by `/opsz` (`kizuna ops tree`) and exported as metrics.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::breaker::BreakerState;

/// What a long-lived task is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// Being built (first start).
    Starting,
    Running,
    /// Failed; coming back after its backoff.
    Restarting,
    /// Failed more often than its restart limit allows: stays down.
    Down,
    /// Stopped on purpose (shutdown).
    Stopped,
}

/// One long-lived task, as `kizuna ops tree` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskInfo {
    pub name: String,
    pub state: TaskState,
    /// Restarts since the process started.
    pub restarts: u64,
    /// The last panic, as its message says.
    pub last_failure: Option<String>,
    /// How long it has been in this state.
    pub for_ms: u64,
}

/// One bounded queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueInfo {
    pub name: String,
    pub depth: usize,
    pub capacity: usize,
    /// Sends refused because it was full.
    pub rejected: u64,
}

/// One circuit breaker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakerInfo {
    pub name: String,
    pub state: BreakerState,
    /// Failures in a row (closed), or the trial's outcome pending (half-open).
    pub consecutive_failures: u32,
    /// Times it has opened since the process started.
    pub opened: u64,
    /// While open: how long until it lets a trial call through.
    pub retry_in_ms: Option<u64>,
}

/// One broadcast hub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubInfo {
    pub name: String,
    pub topics: usize,
    pub subscribers: usize,
    pub delivered: u64,
    /// Messages a full subscriber queue refused (that subscriber must catch up).
    pub dropped: u64,
}

/// Everything `kizuna ops tree` shows (served as JSON at `/opsz`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OpsTree {
    pub tasks: Vec<TaskInfo>,
    pub queues: Vec<QueueInfo>,
    pub breakers: Vec<BreakerInfo>,
    pub hubs: Vec<HubInfo>,
}

impl OpsTree {
    /// Tasks that failed past their restart limit.
    #[must_use]
    pub fn down(&self) -> Vec<&TaskInfo> {
        self.tasks
            .iter()
            .filter(|t| t.state == TaskState::Down)
            .collect()
    }
}

type Reader<T> = Box<dyn Fn() -> Option<T> + Send + Sync>;

/// The registry behind [`OpsTree`]. Cheap to clone; every part of the
/// kernel registers itself here.
#[derive(Clone, Default)]
pub struct Tree {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    tasks: Vec<TaskEntry>,
    queues: Vec<Reader<QueueInfo>>,
    breakers: Vec<Reader<BreakerInfo>>,
    hubs: Vec<Reader<HubInfo>>,
}

/// Short critical sections only, never across an `.await`; a poisoned lock
/// (a panic while holding it) still holds consistent data here.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Tree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a long-lived task (in start order).
    pub(crate) fn task(&self, name: &str) -> TaskEntry {
        let entry = TaskEntry::new(name);
        lock(&self.inner).tasks.push(entry.clone());
        entry
    }

    pub(crate) fn tasks(&self) -> Vec<TaskEntry> {
        lock(&self.inner).tasks.clone()
    }

    /// Kills the running task `name` on purpose (chaos tooling, slice 2.6):
    /// it fails at once, as if it had panicked, and its supervisor restarts
    /// it with the usual backoff, counting the failure towards its restart
    /// limit. `false`: no such task, or it isn't running.
    pub fn kill(&self, name: &str) -> bool {
        let entry = lock(&self.inner)
            .tasks
            .iter()
            .find(|t| t.name() == name)
            .cloned();
        entry.is_some_and(|t| t.kill())
    }

    /// Registers a reader; it is dropped once it returns `None` (its owner is gone).
    pub(crate) fn queue(&self, read: impl Fn() -> Option<QueueInfo> + Send + Sync + 'static) {
        lock(&self.inner).queues.push(Box::new(read));
    }

    pub(crate) fn breaker(&self, read: impl Fn() -> Option<BreakerInfo> + Send + Sync + 'static) {
        lock(&self.inner).breakers.push(Box::new(read));
    }

    pub(crate) fn hub(&self, read: impl Fn() -> Option<HubInfo> + Send + Sync + 'static) {
        lock(&self.inner).hubs.push(Box::new(read));
    }

    /// The live state now.
    #[must_use]
    pub fn snapshot(&self) -> OpsTree {
        let mut inner = lock(&self.inner);
        let tasks = inner.tasks.iter().map(TaskEntry::info).collect();
        fn read_all<T>(readers: &mut Vec<Reader<T>>) -> Vec<T> {
            let mut out = Vec::new();
            readers.retain(|read| match read() {
                Some(info) => {
                    out.push(info);
                    true
                }
                None => false,
            });
            out
        }
        OpsTree {
            tasks,
            queues: read_all(&mut inner.queues),
            breakers: read_all(&mut inner.breakers),
            hubs: read_all(&mut inner.hubs),
        }
    }
}

/// One task's record, shared by its supervisor and its actor.
#[derive(Clone)]
pub(crate) struct TaskEntry {
    inner: Arc<Mutex<TaskRecord>>,
    /// Set when the running instance has stopped normally (shutdown).
    finished: tokio::sync::watch::Sender<bool>,
    /// Wakes the running instance early when it is killed on purpose.
    wake: Arc<tokio::sync::Notify>,
}

struct TaskRecord {
    name: String,
    state: TaskState,
    since: Instant,
    restarts: u64,
    last_failure: Option<String>,
    /// When it failed, recently: sets the backoff.
    recent_failures: VecDeque<Instant>,
    actor: Option<kameo::actor::ActorId>,
    /// Killed on purpose: the running instance fails at its next turn.
    killed: bool,
}

impl TaskEntry {
    fn new(name: &str) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TaskRecord {
                name: name.to_owned(),
                state: TaskState::Starting,
                since: Instant::now(),
                restarts: 0,
                last_failure: None,
                recent_failures: VecDeque::new(),
                actor: None,
                killed: false,
            })),
            finished: tokio::sync::watch::Sender::new(false),
            wake: Arc::new(tokio::sync::Notify::new()),
        }
    }

    /// The running instance stopped normally.
    pub(crate) fn finished(&self) {
        self.finished.send_replace(true);
    }

    /// Until the running instance has stopped normally.
    pub(crate) async fn wait_finished(&self) {
        let _ = self.finished.subscribe().wait_for(|done| *done).await;
    }

    pub(crate) fn name(&self) -> String {
        lock(&self.inner).name.clone()
    }

    fn set(&self, state: TaskState) {
        let mut r = lock(&self.inner);
        if r.state != state {
            r.state = state;
            r.since = Instant::now();
        }
    }

    /// It failed (a panic): the message, and the failure for the backoff.
    pub(crate) fn failed(&self, message: String, window: Duration) {
        let now = Instant::now();
        let mut r = lock(&self.inner);
        r.last_failure = Some(message);
        r.recent_failures.push_back(now);
        while r
            .recent_failures
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) > window)
        {
            r.recent_failures.pop_front();
        }
        r.state = TaskState::Restarting;
        r.since = now;
    }

    /// Starting again after a failure: how many failed recently (sets the backoff).
    pub(crate) fn recent_failures(&self) -> usize {
        lock(&self.inner).recent_failures.len()
    }

    /// Started (again): counts a restart unless it is the first start.
    pub(crate) fn started(&self, actor: kameo::actor::ActorId) {
        let mut r = lock(&self.inner);
        if r.state != TaskState::Starting {
            r.restarts += 1;
        }
        r.actor = Some(actor);
        drop(r);
        self.set(TaskState::Running);
    }

    /// Past its restart limit: nothing is left to stop.
    pub(crate) fn down(&self) {
        self.set(TaskState::Down);
        self.finished();
    }

    pub(crate) fn stopped(&self) {
        self.set(TaskState::Stopped);
    }

    pub(crate) fn is(&self, actor: kameo::actor::ActorId) -> bool {
        lock(&self.inner).actor == Some(actor)
    }

    /// Marks the running instance killed and wakes it; `false` unless it is
    /// running.
    fn kill(&self) -> bool {
        let mut r = lock(&self.inner);
        if r.state != TaskState::Running {
            return false;
        }
        r.killed = true;
        drop(r);
        self.wake.notify_one();
        true
    }

    /// Whether it was killed (and forgets it): the instance then fails.
    pub(crate) fn take_killed(&self) -> bool {
        std::mem::take(&mut lock(&self.inner).killed)
    }

    /// Resolves when the instance is killed (its next turn comes early).
    pub(crate) async fn woken(&self) {
        self.wake.notified().await;
    }

    pub(crate) fn state(&self) -> TaskState {
        lock(&self.inner).state
    }

    pub(crate) fn info(&self) -> TaskInfo {
        let r = lock(&self.inner);
        TaskInfo {
            name: r.name.clone(),
            state: r.state,
            restarts: r.restarts,
            last_failure: r.last_failure.clone(),
            for_ms: u64::try_from(r.since.elapsed().as_millis()).unwrap_or(u64::MAX),
        }
    }
}
