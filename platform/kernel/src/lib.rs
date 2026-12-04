//! The server's small runtime (slice 2.1; ADR 030; docs/02-ARCHITECTURE.md §5).
//!
//! It gives the guarantees chat needs on one node (a panic stays local,
//! queues are bounded, a slow dependency fails fast, shutdown is orderly)
//! and nothing that only matters with several (those wait for 15.5):
//!
//! - [`supervisor`]: long-lived stateful tasks under **kameo** supervision:
//!   a panicking task is restarted after a short backoff (5 ms → 1 s, with
//!   jitter), at most 5 times in 5 s; past that it stays down, reports
//!   unhealthy and raises an alert. It never takes anything else down.
//! - [`handler`]: `catch_unwind` around a request handler (a panic fails
//!   that request, nothing else) and the watchdog, which records slow
//!   handlers and never restarts anything.
//! - [`queue`]: named bounded channels; a full queue rejects (`Overloaded`).
//! - [`hub`]: in-process fan-out by topic, one bounded queue per subscriber,
//!   so one slow subscriber never slows the rest.
//! - [`breaker`]: a circuit breaker per dependency. Dependencies are not
//!   supervised: a failing one opens its breaker and callers fail fast.
//! - [`shutdown`]: one stop signal; subsystems stop in reverse start order,
//!   each within its grace period.
//! - [`tree`]: all of the above as live state, for `kizuna ops tree`, and as
//!   metrics for the OpenObserve Runtime dashboard.

pub mod breaker;
pub mod handler;
pub mod hub;
mod metrics;
pub mod queue;
pub mod shutdown;
pub mod supervisor;
pub mod tree;

pub use breaker::{Breaker, BreakerConfig, BreakerError, BreakerState};
pub use handler::Panicked;
pub use hub::Hub;
pub use metrics::METRICS;
pub use queue::{Overloaded, QueueSender};
pub use shutdown::{Shutdown, Stopped, Stopping};
pub use supervisor::{Kernel, LongLived, Pace, RestartLimit, TaskSpec};
pub use tree::{OpsTree, TaskState, Tree};
