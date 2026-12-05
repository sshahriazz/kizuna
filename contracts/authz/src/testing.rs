//! A throwaway SpiceDB for tests: `spicedb serve-testing` on free loopback
//! ports, stopped when dropped. Every preshared key gets its own empty
//! in-memory datastore, so each test picks its own ([`TestSpiceDb::clients`])
//! and tests share one server without seeing each other.
//!
//! Needs the `spicedb` binary (the version dev runs: `brew install
//! authzed/tap/spicedb`; CI installs it). Without it [`TestSpiceDb::start`]
//! says so and returns `None`, unless `KIZUNA_REQUIRE_SPICEDB=1` (CI), where
//! that's a failure.

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tonic::transport::{Channel, Endpoint};

use crate::{Bearer, Clients, spicedb};

pub struct TestSpiceDb {
    child: Child,
    channel: Channel,
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .expect("a free loopback port")
}

impl TestSpiceDb {
    /// Starts one and waits until it answers (up to 15 s).
    ///
    /// # Panics
    /// If it doesn't start, or `spicedb` is missing while
    /// `KIZUNA_REQUIRE_SPICEDB=1`.
    pub async fn start() -> Option<Self> {
        let binary = std::env::var("KIZUNA_SPICEDB_BIN").unwrap_or_else(|_| "spicedb".into());
        let (grpc, readonly) = (free_port(), free_port());
        let spawned = Command::new(&binary)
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
            .stderr(Stdio::null())
            .spawn();
        let child = match spawned {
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
        let channel = Endpoint::from_shared(format!("http://127.0.0.1:{grpc}"))
            .expect("endpoint")
            .connect_timeout(Duration::from_millis(500))
            .connect_lazy();
        let db = Self { child, channel };
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut schema = db.clients("ready-check").schema;
        loop {
            let answer = schema.read_schema(spicedb::ReadSchemaRequest {}).await;
            match answer {
                // Up: it has no schema for this key yet.
                Ok(_) => break,
                Err(s) if s.code() == tonic::Code::NotFound => break,
                Err(s) => {
                    assert!(Instant::now() < deadline, "spicedb didn't start: {s}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }
        Some(db)
    }

    /// Clients for the datastore of `key` (a new, empty one per key).
    ///
    /// # Panics
    /// If `key` isn't printable ASCII.
    #[must_use]
    pub fn clients(&self, key: &str) -> Clients {
        Clients::new(self.channel.clone(), Bearer::new(key).expect("ASCII key"))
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
