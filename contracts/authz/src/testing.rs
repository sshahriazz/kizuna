//! A throwaway SpiceDB for tests: `spicedb serve-testing` on free loopback
//! ports, stopped when dropped. Every preshared key gets its own empty
//! in-memory datastore, so each test picks its own ([`TestSpiceDb::clients`])
//! and tests share one server without seeing each other. Each key is made
//! unique to this run, so a test never meets another process's data even if
//! it reached that process's SpiceDB.
//!
//! A free port is only free when asked: another process may take it before
//! SpiceDB binds it, and SpiceDB then exits. The start watches the child
//! while it waits, and tries again on new ports if it ended; what it said
//! last on stderr is kept for the error.
//!
//! Needs the `spicedb` binary (the version dev runs: `brew install
//! authzed/tap/spicedb`; CI installs it). Without it [`TestSpiceDb::start`]
//! says so and returns `None`, unless `KIZUNA_REQUIRE_SPICEDB=1` (CI), where
//! that's a failure.

use std::collections::VecDeque;
use std::io::{BufRead as _, BufReader};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tonic::transport::{Channel, Endpoint};

use crate::{Bearer, Clients, spicedb};

/// Tries on new ports before giving up.
const ATTEMPTS: usize = 3;
/// Lines of stderr kept for the error.
const TAIL: usize = 20;

pub struct TestSpiceDb {
    child: Child,
    channel: Channel,
    /// Appended to every key: unique to this run.
    run: String,
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .expect("a free loopback port")
}

/// Unique to this run: the process, the time and a count.
fn run_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{n}", std::process::id())
}

/// The last [`TAIL`] lines `child` writes to stderr, read on a thread.
fn keep_tail(child: &mut Child) -> Arc<Mutex<VecDeque<String>>> {
    let tail = Arc::new(Mutex::new(VecDeque::new()));
    if let Some(stderr) = child.stderr.take() {
        let lines = Arc::clone(&tail);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut lines = lines.lock().unwrap_or_else(PoisonError::into_inner);
                if lines.len() == TAIL {
                    lines.pop_front();
                }
                lines.push_back(line);
            }
        });
    }
    tail
}

fn said(tail: &Mutex<VecDeque<String>>) -> String {
    let lines = tail.lock().unwrap_or_else(PoisonError::into_inner);
    lines.iter().cloned().collect::<Vec<_>>().join("\n")
}

/// How one try went.
enum Try {
    Up(TestSpiceDb),
    /// It ended before answering (its port taken meanwhile): what it said.
    Ended(String),
}

impl TestSpiceDb {
    /// Starts one and waits until it answers (up to 15 s), on new ports if
    /// one ended before answering.
    ///
    /// # Panics
    /// If it doesn't start, or `spicedb` is missing while
    /// `KIZUNA_REQUIRE_SPICEDB=1`.
    pub async fn start() -> Option<Self> {
        let binary = std::env::var("KIZUNA_SPICEDB_BIN").unwrap_or_else(|_| "spicedb".into());
        let mut ended = Vec::new();
        for _ in 0..ATTEMPTS {
            match Self::try_start(&binary).await? {
                Try::Up(db) => return Some(db),
                Try::Ended(why) => ended.push(why),
            }
        }
        panic!(
            "spicedb ended before answering, {ATTEMPTS} times; it said:\n{}",
            ended.join("\n---\n")
        );
    }

    async fn try_start(binary: &str) -> Option<Try> {
        let (grpc, readonly) = (free_port(), free_port());
        let spawned = Command::new(binary)
            .args([
                "serve-testing",
                "--grpc-addr",
                &format!("127.0.0.1:{grpc}"),
                "--readonly-grpc-addr",
                &format!("127.0.0.1:{readonly}"),
                "--log-level",
                "warn",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                assert!(
                    std::env::var_os("KIZUNA_REQUIRE_SPICEDB").is_none_or(|v| v != "1"),
                    "KIZUNA_REQUIRE_SPICEDB=1 but `{binary}` isn't installed"
                );
                eprintln!("skipped: `{binary}` isn't installed (brew install authzed/tap/spicedb)");
                return None;
            }
            Err(err) => panic!("starting {binary}: {err}"),
        };
        let tail = keep_tail(&mut child);
        let channel = Endpoint::from_shared(format!("http://127.0.0.1:{grpc}"))
            .expect("endpoint")
            .connect_timeout(Duration::from_millis(500))
            .connect_lazy();
        let mut db = Self {
            child,
            channel,
            run: run_id(),
        };
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut schema = db.clients("ready-check").schema;
        loop {
            // Ended: whatever answers on its port isn't ours.
            if let Ok(Some(status)) = db.child.try_wait() {
                return Some(Try::Ended(format!("{status}: {}", said(&tail))));
            }
            let answer = schema.read_schema(spicedb::ReadSchemaRequest {}).await;
            match answer {
                // Up: it has no schema for this key yet.
                Ok(_) => break,
                Err(s) if s.code() == tonic::Code::NotFound => break,
                Err(s) => {
                    assert!(
                        Instant::now() < deadline,
                        "spicedb didn't start: {s}; it said:\n{}",
                        said(&tail)
                    );
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }
        // Answered, but maybe another's on a port ours lost: ours must still run.
        if let Ok(Some(status)) = db.child.try_wait() {
            return Some(Try::Ended(format!("{status}: {}", said(&tail))));
        }
        Some(Try::Up(db))
    }

    /// Clients for the datastore of `key` (a new, empty one per key, and
    /// per run: the key is made unique to this one).
    ///
    /// # Panics
    /// If `key` isn't printable ASCII.
    #[must_use]
    pub fn clients(&self, key: &str) -> Clients {
        Clients::new(self.channel.clone(), self.bearer(key))
    }

    /// The preshared key for the datastore of `key`, made unique to this
    /// run (for callers that build their own clients on [`Self::channel`]).
    ///
    /// # Panics
    /// If `key` isn't printable ASCII.
    #[must_use]
    pub fn bearer(&self, key: &str) -> Bearer {
        Bearer::new(&format!("{key}-{}", self.run)).expect("ASCII key")
    }

    /// The gRPC connection itself.
    #[must_use]
    pub fn channel(&self) -> Channel {
        self.channel.clone()
    }
}

impl Drop for TestSpiceDb {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
