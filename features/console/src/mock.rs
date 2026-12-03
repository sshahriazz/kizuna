//! Invented, deterministic server data for the console: a supervision
//! tree, three nodes, where channels live, and the events and numbers they
//! produce. Nothing here is a real server.

use kizuna_client_core::mock;

// ── supervision ─────────────────────────────────────────────────────────────

/// One supervisor or process as the server starts it.
#[derive(Debug, Clone)]
pub struct ProcSeed {
    pub name: String,
    /// What it is: `"one_for_one supervisor"`, `"ChannelActor"`…
    pub kind: &'static str,
    pub depth: usize,
    pub supervisor: bool,
    /// Usual mailbox depth.
    pub load: u32,
    pub capacity: u32,
    /// Restarts before the console opened.
    pub restarts: u32,
    pub expanded: bool,
}

fn sup(name: &str, strategy: &'static str, depth: usize, expanded: bool) -> ProcSeed {
    ProcSeed {
        name: name.to_owned(),
        kind: strategy,
        depth,
        supervisor: true,
        load: 1,
        capacity: 64,
        restarts: 0,
        expanded,
    }
}

fn worker(name: &str, kind: &'static str, depth: usize, load: u32, restarts: u32) -> ProcSeed {
    ProcSeed {
        name: name.to_owned(),
        kind,
        depth,
        supervisor: false,
        load,
        capacity: 1_000,
        restarts,
        expanded: false,
    }
}

/// The tree in order (parents before their children), as on one node with
/// every role.
#[must_use]
pub fn tree() -> Vec<ProcSeed> {
    let mut t = vec![
        sup("Root", "rest_for_one supervisor", 0, true),
        sup("GatewaySup", "rest_for_one supervisor", 1, true),
        worker("Listener", "Accept loop", 2, 3, 0),
        worker("RateLimiter", "Token buckets", 2, 12, 0),
        sup("SessionSup", "one_for_one supervisor", 2, false),
    ];
    for (i, restarts) in [0, 1, 4, 0].into_iter().enumerate() {
        t.push(worker(
            &format!("Connection worker {}", i + 1),
            "SessionActor",
            3,
            20 + 9 * i as u32,
            restarts,
        ));
    }
    t.push(sup("ChannelSup", "one_for_one supervisor", 1, true));
    for c in mock::channels() {
        let load = (c.members / 12).clamp(2, 140);
        let restarts = match c.id {
            "dev-ops" => 2,
            "general" => 1,
            _ => 0,
        };
        t.push(worker(c.id, "ChannelActor", 2, load, restarts));
    }
    t.push(sup("PresenceSup", "one_for_one supervisor", 1, true));
    t.push(worker("Presence shard 0", "PresenceShard", 2, 34, 0));
    t.push(worker("Presence shard 1", "PresenceShard", 2, 29, 0));
    t.push(sup("SyncSup", "one_for_one supervisor", 1, true));
    t.push(worker("Sync engine", "SyncWorker", 2, 48, 0));
    t.push(worker("Outbox relay", "OutboxRelay", 2, 16, 0));
    t.push(worker("Search indexer", "Consumer", 1, 210, 1));
    t.push(worker("Agents broker", "AgentBroker", 1, 7, 0));
    t
}

/// A number from 0 to `n - 1` that moves with `tick` and differs for each
/// `salt`: the console's deterministic "noise".
#[must_use]
pub fn wobble(tick: u64, salt: u64, n: u64) -> u64 {
    let mut x = tick
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(salt.wrapping_mul(1_442_695_040_888_963_407));
    x ^= x >> 29;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 32;
    x % n.max(1)
}

// ── nodes ───────────────────────────────────────────────────────────────────

pub struct NodeSeed {
    pub name: &'static str,
    pub roles: &'static str,
    pub cpu: u32,
    pub memory_mb: u32,
    pub connections: u32,
    pub healthy: bool,
}

pub const MEMORY_TOTAL_MB: u32 = 2_048;

pub const NODES: [NodeSeed; 3] = [
    NodeSeed {
        name: "node-a",
        roles: "Gateway, domain",
        cpu: 42,
        memory_mb: 1_310,
        connections: 812,
        healthy: true,
    },
    NodeSeed {
        name: "node-b",
        roles: "Gateway, domain, jobs",
        cpu: 37,
        memory_mb: 1_128,
        connections: 472,
        healthy: true,
    },
    NodeSeed {
        name: "node-c",
        roles: "Domain",
        cpu: 96,
        memory_mb: 1_960,
        connections: 0,
        healthy: false,
    },
];

/// Where each channel lives when the console opens (index into [`NODES`]).
#[must_use]
pub fn placement(channel: &str) -> usize {
    match channel {
        "announcements" | "general" | "security" => 0,
        "design" | "ideas" | "music" | "random" => 1,
        _ => 2,
    }
}

// ── events ──────────────────────────────────────────────────────────────────

/// Events in the tail when the console opens.
pub const BACKLOG: u64 = 600;
/// New events a second.
pub const EVENTS_PER_TICK: u64 = 2;
/// The time of the first event: 10:55:00.
pub const START: u64 = 10 * 3600 + 55 * 60;

/// (level 0 debug … 3 error, source, message): what the server says, in
/// turn.
pub const TEMPLATES: [(u8, &str, &str); 16] = [
    (1, "gateway", "Session opened for {person} (desktop)"),
    (0, "channel:general", "Mailbox depth {n}"),
    (1, "sync", "Delivered {n} messages to 3 devices"),
    (0, "gateway", "Ping from session 4,2{n}"),
    (1, "channel:design", "Message stored ({n}0 bytes)"),
    (2, "presence", "Shard 1 heartbeat late by 1{n}0 ms"),
    (1, "agents", "Release assistant posted in #deploys"),
    (0, "search", "Indexed batch of {n} documents"),
    (1, "gateway", "Session closed for {person} (idle)"),
    (2, "node-c", "Missed heartbeat; {n} of 5"),
    (1, "jobs", "Thumbnail job finished in {n}0 ms"),
    (0, "channel:dev-ops", "Mailbox depth {n}"),
    (3, "search", "Index batch failed; retrying in 2 s"),
    (1, "sync", "Device caught up after {n} s offline"),
    (2, "ratelimit", "{person} hit the message rate limit"),
    (1, "channel:random", "Reaction added by {person}"),
];
