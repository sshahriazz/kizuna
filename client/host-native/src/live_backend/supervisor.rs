//! The socket thread's supervisor (O6, plan step C5.6): a panic on the
//! thread never leaves the app silently disconnected.
//!
//! The thread's entry point runs each driver under `catch_unwind`. After
//! a panic the old runtime goes, its socket with it (no goodbye), and:
//!
//! - **The log says so**, at error level, through the `log` facade (the
//!   app's logger; the app's panic hook logs the panic itself the same
//!   way): that it panicked and what comes next. The panic's message only when it is a literal in the code; a
//!   formatted one could carry what it formatted (a token, an address
//!   with one), so it is left out.
//! - **A restart, after a wait:** full jitter up to the reconnect
//!   backoff's ceiling ([`backoff_ceiling`]) for the panics so far, shown
//!   as `Reconnecting { attempt, retry_at }`, then `Connecting`, a fresh
//!   runtime and a new `Connection` on what is [`Kept`]: the session the
//!   app last set, the same idempotency keys' prefix, the session to
//!   resume (the last welcome's token and the newest event seen, handed
//!   over: owner D13, so the restart resumes and what was missed is
//!   replayed, as after a blip; the ticket moves on with each event the
//!   app was handed, so none comes twice), and the commands not answered
//!   yet, which go again with the keys they had (the outbox after a drop,
//!   only those safe to repeat). A restart resumes from one place at most
//!   once: one that panicked again before moving on (an event it can't
//!   take, replayed again and again) starts a new session instead. What the
//!   app sent meanwhile waits in the channel. A server that can no longer
//!   resume it starts a new session, and a signed-in engine catches up in
//!   full.
//! - **Bounded:** the [`PANIC_LIMIT`]th panic within [`PANIC_WINDOW`]
//!   stops the restarts: the app hears `Status::Failed` ("Can't connect",
//!   a stable state with its banner and Retry: owner D13), commands wait
//!   as they do offline, and only Retry ([`Backend::retry_now`]) starts
//!   again, the count starting over.
//!
//! The release profiles keep `panic = "unwind"` (the workspace's
//! `Cargo.toml`), which this relies on.
//!
//! [`Backend::retry_now`]: kizuna_client_core::backend::Backend::retry_now

use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use kizuna_client_core::backend::{Command, CommandId, Event, IdempotencyKey, Refusal, Status};
use kizuna_client_protocol::connection::{MAX_UNANSWERED, ResumeTicket, backoff_ceiling};
use kizuna_client_protocol::wire::ClientInfo;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

use super::driver::Driver;
use super::{Out, ToConn};

/// Panics this close together count as rapid…
pub const PANIC_WINDOW: Duration = Duration::from_secs(60);
/// …and this many rapid ones stop the restarts until Retry.
pub const PANIC_LIMIT: usize = 5;

/// The most a restart waits after `n` rapid panics (tests shorten it).
pub(super) type Ceiling = fn(u32) -> Duration;

/// The reconnect backoff's ceiling, shipped.
pub(super) const RESTART_CEILING: Ceiling = backoff_ceiling;

/// What outlives a panic on the socket thread: who to connect as, the
/// way in and out, and the commands not answered yet.
pub(super) struct Kept {
    /// The gateway's `ws(s)://` address.
    pub(super) url: String,
    pub(super) client: ClientInfo,
    pub(super) rx: mpsc::UnboundedReceiver<ToConn>,
    pub(super) out: Out,
    /// The token the connection says hello with (a copy: the connection
    /// decides). Every `SignedOut` it emits is about the token it holds
    /// then (frames from a socket it let go of are ignored, and its output
    /// is carried out before the next new session is fed in), so the
    /// app is told which session ended (C17: the app drops one about an
    /// earlier session).
    pub(super) session: Option<String>,
    /// With a command's id, its idempotency key: one per backend, so a
    /// command that goes again after a restart has the key it had.
    pub(super) key_prefix: [u8; 8],
    /// The commands sent under an earlier run's key (O4), which a new
    /// connection keeps too, Retry included. At most a kept outbox's worth
    /// a run.
    pub(super) keys: BTreeMap<CommandId, IdempotencyKey>,
    /// Commands handed to a connection and not answered yet (a copy: the
    /// connection holds its own), so a new one can send them after a
    /// panic. At most `MAX_UNANSWERED`, as the connection holds.
    pub(super) unanswered: BTreeMap<CommandId, Command>,
    /// The session the connection would resume next (a copy, kept as it
    /// changes), handed to the next connection after a panic. Secret.
    pub(super) resume: Option<ResumeTicket>,
    /// Where the last restart resumed from (its ticket's `seen`): never
    /// again from there.
    pub(super) resumed_at: Option<u64>,
}

impl Kept {
    /// The app sent command `id`: kept until answered. One already kept
    /// is left to its first answer, as the connection leaves it.
    pub(super) fn take(&mut self, id: CommandId, command: &Command) {
        self.unanswered.entry(id).or_insert_with(|| command.clone());
    }

    fn emit(&self, event: Event) {
        self.out.emit(Box::new(event));
    }
}

/// Runs the socket thread: a driver, and after each panic another.
pub(super) struct Supervisor {
    kept: Kept,
    ceiling: Ceiling,
    /// When the rapid panics came, oldest first (within [`PANIC_WINDOW`]).
    panics: VecDeque<Instant>,
}

impl Supervisor {
    pub(super) fn new(kept: Kept, ceiling: Ceiling) -> Self {
        Self {
            kept,
            ceiling,
            panics: VecDeque::new(),
        }
    }

    /// The thread's entry point, on `runtime` first: until the app is
    /// gone (its driver ends), or it stays gone while the restarts are
    /// stopped.
    pub(super) fn run(mut self, mut runtime: Runtime) {
        loop {
            let kept = &mut self.kept;
            let ended = catch_unwind(AssertUnwindSafe(|| {
                runtime.block_on(Driver::new(kept).run());
            }));
            // The runtime goes, and the socket with it (no goodbye).
            drop(runtime);
            let Err(payload) = ended else {
                return;
            };
            match self.after_panic(payload.as_ref()) {
                Some(next) => runtime = next,
                None => return,
            }
        }
    }

    /// After a panic: a wait, then a fresh runtime (and `Connecting`);
    /// or, the [`PANIC_LIMIT`]th rapid one, nothing until Retry. `None`:
    /// the app is gone.
    fn after_panic(&mut self, payload: &(dyn Any + Send)) -> Option<Runtime> {
        let now = Instant::now();
        let rapid = self.rapid(now);
        if rapid >= PANIC_LIMIT {
            log_panic(payload, "stopped restarting it until Retry");
            self.stopped()?;
        } else {
            let wait = restart_wait((self.ceiling)(attempt(rapid)));
            log_panic(
                payload,
                &format!(
                    "restarting it in {} ms ({rapid} of {PANIC_LIMIT} in a minute)",
                    wait.as_millis()
                ),
            );
            self.kept.out.reconnecting(attempt(rapid), now + wait);
            std::thread::sleep(wait);
        }
        loop {
            match fresh_runtime() {
                Ok(runtime) => {
                    self.kept.emit(Event::Status(Status::Connecting));
                    return Some(runtime);
                }
                Err(e) => {
                    log::error!("{e}");
                    self.stopped()?;
                }
            }
        }
    }

    /// Counts a panic at `now`: how many came within [`PANIC_WINDOW`].
    fn rapid(&mut self, now: Instant) -> usize {
        while self
            .panics
            .front()
            .is_some_and(|at| now.duration_since(*at) >= PANIC_WINDOW)
        {
            self.panics.pop_front();
        }
        self.panics.push_back(now);
        self.panics.len()
    }

    /// Restarts stopped: the app hears `Failed` ("Can't connect") and its
    /// commands wait (`Queued`, as offline, the kept ones too) until
    /// Retry, which starts again with the count at zero. `None`: the app
    /// is gone.
    fn stopped(&mut self) -> Option<()> {
        // Retry starts a new session: whatever kept failing isn't replayed.
        self.kept.resume = None;
        self.kept.resumed_at = None;
        self.kept.emit(Event::Status(Status::Failed));
        for id in self.kept.unanswered.keys() {
            self.kept.emit(Event::Queued(*id));
        }
        loop {
            match self.kept.rx.blocking_recv()? {
                ToConn::RetryNow => {
                    self.panics.clear();
                    return Some(());
                }
                ToConn::Send(id, command) | ToConn::Resend(id, command) => {
                    self.hold(id, command);
                }
                // Its earlier run's key is kept for the next connection.
                ToConn::SendKeyed(id, key, command) => {
                    self.kept.keys.insert(id, key);
                    self.hold(id, command);
                }
                ToConn::Session(token) => self.signed_in_as(token),
                // Only the person's Retry starts again.
                ToConn::Lifecycle(_) => {}
                #[cfg(test)]
                ToConn::Panic => {}
            }
        }
    }

    /// Command `id` while stopped, as a connection waiting holds it: one
    /// already waiting is left be, past `MAX_UNANSWERED` it is refused at
    /// once, else it waits (`Queued`).
    fn hold(&mut self, id: CommandId, command: Command) {
        let kept = &mut self.kept;
        if kept.unanswered.contains_key(&id) {
            return;
        }
        if kept.unanswered.len() >= MAX_UNANSWERED {
            kept.emit(Event::Reply(id, Err(Refusal::NotConnected.into())));
            return;
        }
        kept.unanswered.insert(id, command);
        kept.emit(Event::Queued(id));
    }

    /// A new session while stopped, as the connection takes one: another
    /// person's (or nobody's) refuses every command waiting, in id order,
    /// none sent as the new one (F-C17).
    fn signed_in_as(&mut self, token: Option<String>) {
        let kept = &mut self.kept;
        if kept.session != token {
            for id in std::mem::take(&mut kept.unanswered).into_keys() {
                kept.emit(Event::Reply(id, Err(Refusal::NotConnected.into())));
            }
            // Another person's (or nobody's) session is never resumed.
            kept.resume = None;
            kept.resumed_at = None;
        }
        kept.session = token;
    }
}

/// The socket thread's runtime: one thread, its own.
pub(super) fn fresh_runtime() -> Result<Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("can't start the connection ({e})"))
}

/// The rapid panics so far as a backoff attempt.
fn attempt(rapid: usize) -> u32 {
    u32::try_from(rapid).unwrap_or(u32::MAX)
}

/// Full jitter: random up to `ceiling`, so clients a pushed event broke
/// together don't come back together.
fn restart_wait(ceiling: Duration) -> Duration {
    let most = u64::try_from(ceiling.as_millis()).unwrap_or(u64::MAX);
    Duration::from_millis(fastrand::u64(..=most))
}

/// Says the socket thread panicked, and `then` what comes next. The
/// panic's message only when it is a literal in the code: a formatted
/// one could carry what it formatted.
fn log_panic(payload: &(dyn Any + Send), then: &str) {
    let what = payload
        .downcast_ref::<&'static str>()
        .map_or_else(String::new, |message| format!(" ({message})"));
    log::error!("the connection's thread panicked{what}; {then}");
}
