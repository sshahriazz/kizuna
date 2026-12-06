//! Long-lived stateful tasks under kameo supervision (ADR 030).
//!
//! A task is a loop: [`LongLived::step`] runs one turn and says when to run
//! the next. Each task is a kameo actor that sends itself the next turn, so
//! a panic in a turn stops the actor and its supervisor (the kernel's root
//! actor, one-for-one) starts a fresh one from the task's factory:
//!
//! - **Backoff**, 5 ms after the first failure, doubling to 1 s, with
//!   jitter (kameo restarts at once; the kernel waits in the new actor's
//!   start, by how often the task failed recently).
//! - **Restart limit**, 5 in 5 s by default: past it kameo stops restarting,
//!   the task stays down, `kizuna.task.down` counts it and an error is
//!   logged (the alert). The root keeps everything else running.
//!
//! A task's state is a cache of what Postgres holds; a fresh one rebuilds
//! it. Dependencies are never supervised children: they sit behind
//! breakers ([`crate::breaker`]).

use std::future::Future;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorId, ActorRef, Spawn, WeakActorRef};
use kameo::error::{ActorStopReason, Infallible, PanicError};
use kameo::mailbox;
use kameo::message::{Context, Message};
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use tokio::task::JoinHandle;

use crate::breaker::{Breaker, BreakerConfig};
use crate::hub::Hub;
use crate::metrics;
use crate::queue::{self, QueueSender};
use crate::shutdown::Shutdown;
use crate::tree::{TaskEntry, TaskState, Tree};

/// When to run a task's next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// At once (there is more to do).
    Now,
    /// After this long (polling, or waiting for work).
    After(Duration),
}

/// A long-lived stateful task: the outbox relay, the authz relay, an event
/// consumer, presence; today the dependency probes.
pub trait LongLived: Send + 'static {
    /// One turn of its loop. A panic here is a failure: the task is rebuilt
    /// from its factory after the backoff.
    fn step(&mut self) -> impl Future<Output = Pace> + Send;
}

/// How many restarts a task gets, within what window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartLimit {
    pub restarts: u32,
    pub within: Duration,
}

impl Default for RestartLimit {
    /// 5 in 5 s (docs/02 §5.1).
    fn default() -> Self {
        Self {
            restarts: 5,
            within: Duration::from_secs(5),
        }
    }
}

/// A task's name and how it is supervised.
#[derive(Debug, Clone)]
pub struct TaskSpec {
    /// `"<subsystem>.<task>"`, e.g. `"health.probes"`.
    pub name: &'static str,
    pub limit: RestartLimit,
    /// How long it may take to stop at shutdown.
    pub grace: Duration,
}

impl TaskSpec {
    #[must_use]
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            limit: RestartLimit::default(),
            grace: Duration::from_secs(5),
        }
    }
}

/// The first backoff, and the longest.
pub const BACKOFF_FIRST: Duration = Duration::from_millis(5);
pub const BACKOFF_MAX: Duration = Duration::from_secs(1);

/// How long to wait before restart number `n` within the window (1 is the
/// first), before jitter: 5 ms, 10 ms, 20 ms … up to 1 s.
#[must_use]
pub fn backoff(n: usize) -> Duration {
    let doublings = u32::try_from(n.saturating_sub(1))
        .unwrap_or(u32::MAX)
        .min(16);
    BACKOFF_FIRST
        .saturating_mul(1 << doublings)
        .min(BACKOFF_MAX)
}

/// `delay` with jitter: between 75 % and 125 % of it, never above the max.
#[must_use]
pub fn jitter(delay: Duration, unit: f64) -> Duration {
    delay
        .mul_f64(0.75 + 0.5 * unit.clamp(0.0, 1.0))
        .min(BACKOFF_MAX)
}

// ── the actors ──────────────────────────────────────────────────────────────

/// The root supervisor: one-for-one over every long-lived task. It never
/// stops because a child does.
struct Root {
    tree: Tree,
}

impl Actor for Root {
    type Args = Tree;
    type Error = Infallible;

    fn name() -> &'static str {
        "kizuna.kernel"
    }

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::OneForOne
    }

    async fn on_start(tree: Tree, _: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(Self { tree })
    }

    /// Only called for a child kameo did not restart: stopped on purpose,
    /// or past its restart limit.
    async fn on_link_died(
        &mut self,
        _: WeakActorRef<Self>,
        id: ActorId,
        reason: ActorStopReason,
    ) -> Result<ControlFlow<ActorStopReason>, Self::Error> {
        if let Some(task) = self.tree.tasks().into_iter().find(|t| t.is(id)) {
            if reason.is_normal() || task.state() == TaskState::Stopped {
                task.stopped();
            } else {
                task.down();
                let name = task.name();
                metrics::task_down(&name);
                tracing::error!(
                    task = %name,
                    reason = %reason,
                    "task down: it failed more often than its restart limit allows; \
                     it stays down until the node restarts"
                );
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

/// Runs one turn.
struct Turn;

type Factory<T> = Arc<dyn Fn() -> T + Send + Sync>;

struct WorkerArgs<T> {
    factory: Factory<T>,
    entry: TaskEntry,
    window: Duration,
}

impl<T> Clone for WorkerArgs<T> {
    fn clone(&self) -> Self {
        Self {
            factory: Arc::clone(&self.factory),
            entry: self.entry.clone(),
            window: self.window,
        }
    }
}

/// One long-lived task as a kameo actor.
struct Worker<T: LongLived> {
    task: T,
    entry: TaskEntry,
    window: Duration,
    /// The timer that sends the next turn.
    next: Option<JoinHandle<()>>,
}

impl<T: LongLived> Actor for Worker<T> {
    type Args = WorkerArgs<T>;
    type Error = Infallible;

    fn name() -> &'static str {
        "kizuna.task"
    }

    async fn on_start(args: Self::Args, me: ActorRef<Self>) -> Result<Self, Self::Error> {
        let restarting = args.entry.state() == TaskState::Restarting;
        if restarting {
            let failures = args.entry.recent_failures().max(1);
            tokio::time::sleep(jitter(backoff(failures), fastrand::f64())).await;
        }
        let task = (args.factory)();
        args.entry.started(me.id());
        if restarting {
            metrics::task_restarted(&args.entry.name());
        }
        // The first turn; the mailbox is empty, so this can't be refused.
        let _ = me.tell(Turn).try_send();
        Ok(Self {
            task,
            entry: args.entry,
            window: args.window,
            next: None,
        })
    }

    async fn on_panic(
        &mut self,
        _: WeakActorRef<Self>,
        err: PanicError,
    ) -> Result<ControlFlow<ActorStopReason>, Self::Error> {
        let message = err
            .with_str(str::to_owned)
            .unwrap_or_else(|| err.to_string());
        let name = self.entry.name();
        tracing::warn!(task = %name, panic = %message, "task failed; restarting it");
        self.entry.failed(message, self.window);
        if let Some(next) = self.next.take() {
            next.abort();
        }
        Ok(ControlFlow::Break(ActorStopReason::Panicked(err)))
    }

    async fn on_stop(
        &mut self,
        _: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        if let Some(next) = self.next.take() {
            next.abort();
        }
        if reason.is_normal() {
            self.entry.finished();
        }
        Ok(())
    }
}

impl<T: LongLived> Message<Turn> for Worker<T> {
    type Reply = ();

    async fn handle(&mut self, _: Turn, ctx: &mut Context<Self, Self::Reply>) {
        // Killed on purpose (chaos tooling): fail as a panic would, so the
        // supervisor restarts it the usual way.
        assert!(!self.entry.take_killed(), "killed on purpose (chaos)");
        let pace = self.task.step().await;
        // A strong reference: after a restart kameo gives the new instance
        // a fresh `ActorRef`, so a weak one could not be upgraded. The timer
        // is aborted when the actor stops or fails, so it keeps nothing alive.
        let me = ctx.actor_ref().clone();
        match pace {
            Pace::Now => {
                let _ = me.tell(Turn).try_send();
            }
            Pace::After(delay) => {
                let entry = self.entry.clone();
                self.next = Some(tokio::spawn(async move {
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        // Killed: the next turn comes now, and fails.
                        () = entry.woken() => {}
                    }
                    let _ = me.tell(Turn).await;
                }));
            }
        }
    }
}

// ── the kernel ──────────────────────────────────────────────────────────────

/// The runtime of one node: its tasks, queues, hubs, breakers and shutdown.
#[derive(Clone)]
pub struct Kernel {
    tree: Tree,
    root: ActorRef<Root>,
    shutdown: Shutdown,
}

impl Kernel {
    /// Starts the root supervisor and exports the tree as metrics. Inside a
    /// Tokio runtime.
    #[must_use]
    pub fn start() -> Self {
        let tree = Tree::new();
        metrics::observe(&tree);
        let root = Root::spawn(tree.clone());
        let shutdown = Shutdown::new();
        // Last to stop: anything still running past its grace stops with it.
        let last = root.clone();
        shutdown.on_stop("kernel", Duration::from_secs(1), move || async move {
            let _ = last.stop_gracefully().await;
            last.wait_for_shutdown().await;
        });
        Self {
            tree,
            root,
            shutdown,
        }
    }

    /// The live state (`kizuna ops tree`).
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The node's shutdown: its signal, and what stops when.
    #[must_use]
    pub fn shutdown(&self) -> &Shutdown {
        &self.shutdown
    }

    /// Starts `factory`'s task under supervision; at shutdown it stops
    /// before everything started earlier.
    pub async fn supervise<T: LongLived>(
        &self,
        spec: TaskSpec,
        factory: impl Fn() -> T + Send + Sync + 'static,
    ) {
        let entry = self.tree.task(spec.name);
        metrics::task_registered(spec.name);
        let args = WorkerArgs {
            factory: Arc::new(factory),
            entry: entry.clone(),
            window: spec.limit.within,
        };
        let worker = Worker::supervise(&self.root, args)
            // A task never ends on its own; it is restarted unless stopped.
            .restart_policy(RestartPolicy::Transient)
            .restart_limit(spec.limit.restarts, spec.limit.within)
            .spawn_with_mailbox(mailbox::bounded(8))
            .await;
        self.shutdown
            .on_stop(spec.name, spec.grace, move || async move {
                entry.stopped();
                // Reaches whichever instance runs now (restarts keep the mailbox).
                let _ = worker.stop_gracefully().await;
                entry.wait_finished().await;
            });
    }

    /// A circuit breaker for the dependency `name`, shown in the tree.
    #[must_use]
    pub fn breaker(&self, name: &'static str, config: BreakerConfig) -> Breaker {
        Breaker::new(name, config, &self.tree)
    }

    /// A named bounded queue, its depth shown in the tree.
    #[must_use]
    pub fn queue<T: Send + 'static>(
        &self,
        name: &'static str,
        capacity: usize,
    ) -> (QueueSender<T>, tokio::sync::mpsc::Receiver<T>) {
        queue::bounded(&self.tree, name, capacity)
    }

    /// A broadcast hub, shown in the tree.
    #[must_use]
    pub fn hub<T: Clone + Send + 'static>(&self, name: &'static str) -> Hub<T> {
        Hub::new(name, &self.tree)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Counts its turns; panics on the turns listed in `fail_on` (shared
    /// across restarts, so a fresh instance keeps failing as told).
    struct Counter {
        turns: Arc<AtomicU32>,
        fail_from: u32,
    }

    impl LongLived for Counter {
        async fn step(&mut self) -> Pace {
            let n = self.turns.fetch_add(1, Ordering::SeqCst) + 1;
            assert!(n < self.fail_from, "turn {n} fails on purpose");
            Pace::After(Duration::from_millis(1))
        }
    }

    async fn until(what: &str, mut done: impl FnMut() -> bool) {
        let started = std::time::Instant::now();
        while !done() {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "timed out waiting for {what}"
            );
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    fn task(kernel: &Kernel, name: &str) -> crate::tree::TaskInfo {
        kernel
            .tree()
            .snapshot()
            .tasks
            .into_iter()
            .find(|t| t.name == name)
            .expect("registered")
    }

    /// Kernel guarantee 1 (docs/02 §5.3), and the slice's: a panicking task
    /// is back within 50 ms, and nothing else notices.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_panicking_task_is_restarted_within_50_ms() {
        let kernel = Kernel::start();
        let turns = Arc::new(AtomicU32::new(0));
        let t = Arc::clone(&turns);
        // Fails once, on its 3rd turn.
        let failed_once = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let f = Arc::clone(&failed_once);
        kernel
            .supervise(TaskSpec::new("test.flaky"), move || Counter {
                turns: Arc::clone(&t),
                fail_from: if f.swap(true, Ordering::SeqCst) {
                    u32::MAX
                } else {
                    3
                },
            })
            .await;
        let other = Arc::new(AtomicU32::new(0));
        let o = Arc::clone(&other);
        kernel
            .supervise(TaskSpec::new("test.steady"), move || Counter {
                turns: Arc::clone(&o),
                fail_from: u32::MAX,
            })
            .await;

        until("the panic", || {
            task(&kernel, "test.flaky").last_failure.is_some()
        })
        .await;
        let failed_at = std::time::Instant::now();
        until("the restart", || {
            let t = task(&kernel, "test.flaky");
            t.state == TaskState::Running && t.restarts == 1
        })
        .await;
        let took = failed_at.elapsed();
        assert!(took < Duration::from_millis(50), "restarted after {took:?}");
        // It runs again, and the other task never stopped.
        let before = turns.load(Ordering::SeqCst);
        until("more turns", || turns.load(Ordering::SeqCst) > before + 2).await;
        let steady = task(&kernel, "test.steady");
        assert_eq!((steady.state, steady.restarts), (TaskState::Running, 0));
        assert!(
            task(&kernel, "test.flaky")
                .last_failure
                .unwrap()
                .contains("fails on purpose")
        );
        kernel.shutdown().run().await;
    }

    /// A long sleeper: one turn, then an hour until the next.
    struct Sleeper {
        turns: Arc<AtomicU32>,
    }

    impl LongLived for Sleeper {
        async fn step(&mut self) -> Pace {
            self.turns.fetch_add(1, Ordering::SeqCst);
            Pace::After(Duration::from_secs(3600))
        }
    }

    /// Chaos tooling (slice 2.6): a task killed on purpose fails at once,
    /// even while it waits for its next turn, and is restarted like any
    /// failed task; its neighbours carry on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_killed_task_is_restarted_at_once_and_alone() {
        let kernel = Kernel::start();
        let turns = Arc::new(AtomicU32::new(0));
        let t = Arc::clone(&turns);
        kernel
            .supervise(TaskSpec::new("test.sleeper"), move || Sleeper {
                turns: Arc::clone(&t),
            })
            .await;
        let other = Arc::new(AtomicU32::new(0));
        let o = Arc::clone(&other);
        kernel
            .supervise(TaskSpec::new("test.steady"), move || Counter {
                turns: Arc::clone(&o),
                fail_from: u32::MAX,
            })
            .await;
        until("its first turn", || turns.load(Ordering::SeqCst) == 1).await;
        until("running", || {
            task(&kernel, "test.sleeper").state == TaskState::Running
        })
        .await;

        assert!(!kernel.tree().kill("test.nobody"), "no such task");
        let killed_at = std::time::Instant::now();
        assert!(kernel.tree().kill("test.sleeper"));
        until("the restart", || {
            let t = task(&kernel, "test.sleeper");
            t.state == TaskState::Running && t.restarts == 1
        })
        .await;
        let took = killed_at.elapsed();
        assert!(
            took < Duration::from_millis(500),
            "restarted after {took:?}"
        );
        // The new instance took its first turn; the failure says why.
        until("a turn after the restart", || {
            turns.load(Ordering::SeqCst) == 2
        })
        .await;
        let t = task(&kernel, "test.sleeper");
        assert!(t.last_failure.unwrap().contains("killed on purpose"));
        let steady = task(&kernel, "test.steady");
        assert_eq!((steady.state, steady.restarts), (TaskState::Running, 0));
        kernel.shutdown().run().await;
    }

    /// Kernel guarantee 3: a restart storm stops at the limit; the task
    /// stays down and the rest of the node carries on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_restart_storm_stops_at_the_limit() {
        let kernel = Kernel::start();
        let turns = Arc::new(AtomicU32::new(0));
        let t = Arc::clone(&turns);
        let mut spec = TaskSpec::new("test.broken");
        spec.limit = RestartLimit {
            restarts: 3,
            within: Duration::from_secs(5),
        };
        kernel
            .supervise(spec, move || Counter {
                turns: Arc::clone(&t),
                fail_from: 0,
            })
            .await;
        let other = Arc::new(AtomicU32::new(0));
        let o = Arc::clone(&other);
        kernel
            .supervise(TaskSpec::new("test.steady"), move || Counter {
                turns: Arc::clone(&o),
                fail_from: u32::MAX,
            })
            .await;
        until("down", || {
            task(&kernel, "test.broken").state == TaskState::Down
        })
        .await;
        // Shutdown doesn't wait for a task that is already down.
        let broken = task(&kernel, "test.broken");
        assert_eq!(broken.restarts, 3, "the first start and 3 restarts");
        assert_eq!(turns.load(Ordering::SeqCst), 4);
        // Stays down.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(turns.load(Ordering::SeqCst), 4);
        assert_eq!(kernel.tree().snapshot().down().len(), 1);
        // The other task keeps going.
        let before = other.load(Ordering::SeqCst);
        until("the other task", || {
            other.load(Ordering::SeqCst) > before + 2
        })
        .await;
        assert_eq!(task(&kernel, "test.steady").state, TaskState::Running);
        let outcomes = kernel.shutdown().run().await;
        assert!(
            outcomes
                .iter()
                .all(|(_, o)| *o == crate::shutdown::Stopped::InTime)
        );
    }

    /// Kernel guarantee 5, for tasks: they stop at shutdown and stay stopped.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tasks_stop_at_shutdown_and_are_not_restarted() {
        let kernel = Kernel::start();
        let turns = Arc::new(AtomicU32::new(0));
        let t = Arc::clone(&turns);
        kernel
            .supervise(TaskSpec::new("test.task"), move || Counter {
                turns: Arc::clone(&t),
                fail_from: u32::MAX,
            })
            .await;
        until("a turn", || turns.load(Ordering::SeqCst) > 0).await;
        let outcomes = kernel.shutdown().run().await;
        assert_eq!(
            outcomes.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            ["test.task", "kernel"]
        );
        assert_eq!(task(&kernel, "test.task").state, TaskState::Stopped);
        let after = turns.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(turns.load(Ordering::SeqCst), after);
    }

    #[test]
    fn backoff_doubles_from_5_ms_to_1_s() {
        assert_eq!(backoff(1), Duration::from_millis(5));
        assert_eq!(backoff(2), Duration::from_millis(10));
        assert_eq!(backoff(3), Duration::from_millis(20));
        assert_eq!(backoff(8), Duration::from_millis(640));
        assert_eq!(backoff(9), BACKOFF_MAX);
        assert_eq!(backoff(1_000), BACKOFF_MAX);
    }

    #[test]
    fn jitter_stays_within_a_quarter_and_the_max() {
        let d = Duration::from_millis(100);
        assert_eq!(jitter(d, 0.0), Duration::from_millis(75));
        assert_eq!(jitter(d, 1.0), Duration::from_millis(125));
        assert_eq!(jitter(BACKOFF_MAX, 1.0), BACKOFF_MAX);
    }
}
