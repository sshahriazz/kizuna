//! Slice 2.3's done-checks against a running `kizuna serve` (`just soak`,
//! `just soak-reconnect`):
//!
//! - `soak`: opens `--connections` WebSocket sessions (`Hello` → `Welcome`),
//!   keeps each alive with heartbeats for `--hold` seconds (more than 2½
//!   heartbeat intervals, so idle timeouts would show), then closes them.
//!   Fails if any connection was refused or dropped.
//! - `reconnect`: connects the app's live backend, closes its session with
//!   the operators' endpoint (`kizuna ops close-session`) and checks that it
//!   reconnects by itself, with a new session.
//!
//! The server's per-IP limits must allow the soak (it all comes from one
//! address); the `just` recipes raise them with `KIZUNA__GATEWAY__*`.

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use kizuna_client_core::backend::{Backend as _, Event, Status};
use kizuna_client_host_native::LiveBackend;
use kizuna_client_host_native::clock::HostClock;
use kizuna_client_protocol::wire::{self, ClientInfo};
use kizuna_contract_envelope::{Body, Heartbeat, decode, encode, frame};
use tokio_tungstenite::tungstenite::Message;

const USAGE: &str =
    "usage: gateway_soak soak [--server URL] [--connections N] [--hold SECONDS] [--ramp PER_SECOND]
       gateway_soak reconnect [--server URL] [--admin HOST:PORT]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str, default: &str| -> String {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    };
    let server = flag("--server", "http://127.0.0.1:7400");
    let outcome = match args.first().map(String::as_str) {
        Some("soak") => {
            let number = |name, default: &str| flag(name, default).parse::<u64>().ok();
            match (
                number("--connections", "10000"),
                number("--hold", "70"),
                number("--ramp", "1000"),
            ) {
                (Some(n), Some(hold), Some(ramp)) => soak(&server, n, hold, ramp.max(1)),
                _ => Err(USAGE.to_owned()),
            }
        }
        Some("reconnect") => reconnect(&server, &flag("--admin", "127.0.0.1:7401")),
        _ => Err(USAGE.to_owned()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("✗ {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Counts {
    welcomed: AtomicUsize,
    open: AtomicUsize,
    refused: AtomicUsize,
    dropped: AtomicUsize,
    heartbeats: AtomicUsize,
}

fn soak(server: &str, connections: u64, hold: u64, ramp: u64) -> Result<(), String> {
    let url = kizuna_client_host_native::gateway::ws_url(server)?;
    let addr = url
        .trim_start_matches("ws://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    if url.starts_with("wss://") {
        return Err("the soak talks to a local server (http://)".to_owned());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let counts = Arc::new(Counts::default());
    let hold = Duration::from_secs(hold);
    println!("soak: {connections} sessions to {url}, held {hold:?}, {ramp}/s");
    runtime.block_on(async {
        let started = Instant::now();
        let mut tasks = Vec::new();
        let every = Duration::from_secs_f64(1.0 / ramp as f64);
        let mut tick = tokio::time::interval(every);
        for _ in 0..connections {
            tick.tick().await;
            let (url, addr, counts) = (url.clone(), addr.clone(), counts.clone());
            tasks.push(tokio::spawn(async move {
                session(&url, &addr, hold, &counts).await;
            }));
        }
        let ramped = started.elapsed();
        println!("  opened in {ramped:.1?}");
        let report = tokio::spawn({
            let counts = counts.clone();
            async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    println!(
                        "  {:>5.0?}: {} open, {} dropped, {} server heartbeats",
                        started.elapsed(),
                        counts.open.load(Ordering::Relaxed),
                        counts.dropped.load(Ordering::Relaxed),
                        counts.heartbeats.load(Ordering::Relaxed),
                    );
                }
            }
        });
        for task in tasks {
            let _ = task.await;
        }
        report.abort();
    });
    let (welcomed, refused, dropped) = (
        counts.welcomed.load(Ordering::Relaxed),
        counts.refused.load(Ordering::Relaxed),
        counts.dropped.load(Ordering::Relaxed),
    );
    println!("  welcomed {welcomed}, refused {refused}, dropped {dropped}");
    if refused == 0 && dropped == 0 && welcomed as u64 == connections {
        println!("✓ {connections} sessions held for {hold:?}");
        Ok(())
    } else {
        Err(format!(
            "{refused} refused and {dropped} dropped of {connections}"
        ))
    }
}

/// One session: hello, then heartbeats until `hold` is up.
async fn session(url: &str, addr: &str, hold: Duration, counts: &Counts) {
    let Ok(tcp) = tokio::net::TcpStream::connect(addr).await else {
        counts.refused.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let Ok((mut ws, _)) = tokio_tungstenite::client_async(url, tcp).await else {
        counts.refused.fetch_add(1, Ordering::Relaxed);
        return;
    };
    // The one Hello (protocol's), as a "soak" device on no channel.
    let soak = ClientInfo {
        client_version: kizuna_build_info::RELEASE.to_owned(),
        platform: "soak".to_owned(),
        channel: String::new(),
    };
    let hello = wire::hello(&soak, None);
    if ws
        .send(Message::Binary(encode(&hello).into()))
        .await
        .is_err()
    {
        counts.refused.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let heartbeat = match ws.next().await {
        Some(Ok(Message::Binary(bytes))) => match decode(&bytes).map(|f| f.body) {
            Ok(Some(Body::Welcome(w))) => Duration::from_millis(w.heartbeat_interval_ms.into()),
            _ => {
                counts.refused.fetch_add(1, Ordering::Relaxed);
                return;
            }
        },
        _ => {
            counts.refused.fetch_add(1, Ordering::Relaxed);
            return;
        }
    };
    counts.welcomed.fetch_add(1, Ordering::Relaxed);
    counts.open.fetch_add(1, Ordering::Relaxed);
    let end = tokio::time::sleep(hold);
    tokio::pin!(end);
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + heartbeat, heartbeat);
    let beat = encode(&frame(Body::Heartbeat(Heartbeat::default())));
    loop {
        tokio::select! {
            () = &mut end => {
                let _ = ws.close(None).await;
                break;
            }
            _ = tick.tick() => {
                if ws.send(Message::Binary(beat.clone().into())).await.is_err() {
                    counts.dropped.fetch_add(1, Ordering::Relaxed);
                    break;
                }
            }
            message = ws.next() => match message {
                Some(Ok(Message::Binary(_))) => {
                    counts.heartbeats.fetch_add(1, Ordering::Relaxed);
                }
                Some(Ok(_)) => {}
                _ => {
                    counts.dropped.fetch_add(1, Ordering::Relaxed);
                    break;
                }
            },
        }
    }
    counts.open.fetch_sub(1, Ordering::Relaxed);
}

fn reconnect(server: &str, admin: &str) -> Result<(), String> {
    let mut backend = LiveBackend::start(server)?;
    let first = wait_for_session(&mut backend, Duration::from_secs(10))?;
    println!("reconnect: connected, session {first}");

    let list = ureq::get(&format!("http://{admin}/opsz/sessions"))
        .call()
        .map_err(|e| format!("listing sessions at {admin}: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let sessions: Vec<serde_json::Value> =
        serde_json::from_str(&list).map_err(|e| e.to_string())?;
    let ours = sessions
        .iter()
        .filter_map(|s| s["id"].as_str())
        .find(|id| id.replace('-', "") == first)
        .ok_or("the server doesn't list our session")?
        .to_owned();
    let closed_at = Instant::now();
    ureq::post(&format!("http://{admin}/opsz/sessions/{ours}/close"))
        .send_empty()
        .map_err(|e| format!("closing the session: {e}"))?;
    println!("  closed it with the operators' endpoint");

    let second = wait_for_session(&mut backend, Duration::from_secs(10))?;
    let took = closed_at.elapsed();
    if second == first {
        return Err("reconnected to the same session".to_owned());
    }
    println!("✓ reconnected by itself in {took:.0?}, session {second}");
    Ok(())
}

/// Polls until a new session is up; its id.
fn wait_for_session(backend: &mut LiveBackend, within: Duration) -> Result<String, String> {
    let clock = HostClock::new();
    let deadline = Instant::now() + within;
    let mut session = None;
    while Instant::now() < deadline {
        for event in backend.poll(clock.now()) {
            match event {
                Event::Welcome(info) => session = Some(info.session_id),
                Event::Status(Status::Connected { .. }) if session.is_some() => {
                    return Ok(session.unwrap_or_default());
                }
                Event::Status(Status::Reconnecting { attempt, .. }) => {
                    println!("  reconnecting (try {attempt})");
                }
                Event::UpdateRequired { .. } => {
                    return Err("the server wants a newer build".to_owned());
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(format!("no session within {within:?}"))
}
