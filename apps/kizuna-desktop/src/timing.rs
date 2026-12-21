//! The app's few waits that aren't motion. Motion's durations are tokens (`cx.theme().motion`);
//! these say how the app behaves, so they live here, the one file allowed to spell them
//! (`xtask/src/boundaries/v2.rs`, `ALLOWED`).

use std::time::Duration;

/// The launch screen offers a way out ("Taking longer than usual", Try again, Work offline)
/// once a step has run this long (v1's `SLOW_AFTER`).
pub const SLOW_LAUNCH: Duration = Duration::from_secs(5);

/// How long the server picker waits for a server to answer its health check (v1's).
pub const SERVER_CHECK: Duration = Duration::from_secs(5);

/// How often a wait on a worker thread (the browser sign-in) looks for its answer (v1's).
pub const WORKER_POLL: Duration = Duration::from_millis(200);

/// How long a new account's onboarding waits, after the username, for the person's workspaces
/// to come in before choosing between the first run and the main window (the main window's Get
/// started covers a list later still, G80).
pub const WORKSPACES_WAIT: Duration = Duration::from_secs(5);
