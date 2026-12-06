//! What a run found: the JSON report (`--json`), the human summary, and
//! the budget gate (slice 6.1: p99 under 100 ms, nothing lost or
//! duplicated, one order for every subscriber of a channel, no errors).

use serde::Serialize;

use crate::ledger::Verdict;
use crate::server::Cpu;
use crate::shared::Counts;
use crate::stats::Summary;

/// The budget a run must keep.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Budget {
    /// Delivery p99 must be below this.
    pub max_p99_ms: f64,
    /// Refused sends, failed or dropped connections allowed.
    pub max_errors: u64,
}

/// The server's memory, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Memory {
    /// Before any connection (median of the samples).
    pub baseline_rss: Option<u64>,
    /// Every connection open and subscribed, idle (median).
    pub connected_rss: Option<u64>,
    /// `(connected - baseline) / connections`.
    pub per_connection: Option<u64>,
    /// The highest sample of the run.
    pub peak_rss: Option<u64>,
}

/// The server's CPU.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct CpuUse {
    /// Every connection open, nothing sent (heartbeats only).
    pub idle: Option<Cpu>,
    /// While messages were sent.
    pub sending: Option<Cpu>,
}

/// The run's shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shape {
    pub server: String,
    pub connections: usize,
    pub workspaces: usize,
    pub channels: usize,
    /// Mean subscribers per channel.
    pub subscribers_per_channel: f64,
    pub target_rate: f64,
    pub achieved_rate: f64,
    pub send_seconds: f64,
    /// From the first connection to the last subscribed.
    pub connect_seconds: f64,
}

/// What a run measured and found, judged by `run`'s budget ([`Report`])
/// or by `soak`'s gate (`crate::soak::report`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Findings {
    pub shape: Shape,
    /// Send → each subscriber's `message_posted` (the budget's number).
    pub delivery: Summary,
    /// Send → the last subscriber's `message_posted`.
    pub fanout: Summary,
    /// Send → the sender's reply.
    pub ack: Summary,
    pub counts: Counts,
    /// Sends with no reply when the run ended.
    pub unanswered: u64,
    pub verdict: Verdict,
    pub memory: Memory,
    pub cpu: CpuUse,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// Its fields sit at the top of the JSON, as they always have.
    #[serde(flatten)]
    pub found: Findings,
    pub budget: Budget,
    /// Why the run failed its budget (empty: it passed).
    pub failures: Vec<String>,
    pub passed: bool,
}

impl Report {
    /// Judges the run against `budget`, filling `failures` and `passed`.
    pub fn judge(&mut self) {
        let mut f = Vec::new();
        let b = self.budget;
        let found = &self.found;
        if found.delivery.count == 0 {
            f.push("no message was delivered".to_owned());
        } else if found.delivery.p99_ms >= b.max_p99_ms {
            f.push(format!(
                "p99 {:.2} ms is not under {:.0} ms",
                found.delivery.p99_ms, b.max_p99_ms
            ));
        }
        f.extend(found.ledger_failures());
        let c = &found.counts;
        let errors = c.refused + c.failed + c.dropped + c.backlogged + found.unanswered;
        if errors > b.max_errors {
            f.push(format!(
                "{errors} errors (refused {}, failed connections {}, dropped {}, loadgen backlog {}, unanswered {}) over the {} allowed",
                c.refused, c.failed, c.dropped, c.backlogged, found.unanswered, b.max_errors
            ));
        }
        self.passed = f.is_empty();
        self.failures = f;
    }

    /// The human summary.
    #[must_use]
    pub fn summary(&self) -> String {
        use std::fmt::Write as _;
        let mut out = self.found.lines();
        if self.passed {
            let _ = writeln!(
                out,
                "✓ within budget (p99 < {:.0} ms, nothing lost or duplicated, one order per channel)",
                self.budget.max_p99_ms
            );
        } else {
            for why in &self.failures {
                let _ = writeln!(out, "✗ {why}");
            }
        }
        out
    }
}

impl Findings {
    /// What the ledger found wrong: lost, duplicated, out of order, seq
    /// collisions, unacknowledged.
    #[must_use]
    pub fn ledger_failures(&self) -> Vec<String> {
        let v = &self.verdict;
        let mut f = Vec::new();
        for (n, what) in [
            (v.lost, "lost"),
            (v.duplicated, "duplicated"),
            (
                v.disagreeing,
                "streams in another order than the channel's other subscribers",
            ),
            (v.seq_collisions, "seq collisions"),
            (v.unacknowledged, "delivered without an acknowledgement"),
        ] {
            if n > 0 {
                f.push(format!("{n} {what}"));
            }
        }
        f
    }

    /// The human summary's measurements, a line each (no verdict).
    #[must_use]
    pub fn lines(&self) -> String {
        use std::fmt::Write as _;
        let mib = |b: Option<u64>| {
            b.map_or_else(
                || "n/a".to_owned(),
                |b| format!("{:.1} MiB", b as f64 / 1_048_576.0),
            )
        };
        let cpu = |c: Option<Cpu>| {
            c.map_or_else(
                || "n/a".to_owned(),
                |c| {
                    format!(
                        "mean {:.0} %, max {:.0} % of one core",
                        c.mean_percent, c.max_percent
                    )
                },
            )
        };
        let s = &self.shape;
        let c = &self.counts;
        let v = &self.verdict;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "loadgen: {} connections to {}, {} channels in {} workspaces (~{:.1} subscribers each)",
            s.connections, s.server, s.channels, s.workspaces, s.subscribers_per_channel
        );
        let _ = writeln!(
            out,
            "  connected and subscribed in {:.1} s; sent {} messages in {:.1} s ({:.1}/s, target {:.1}/s)",
            s.connect_seconds, c.sent, s.send_seconds, s.achieved_rate, s.target_rate
        );
        let _ = writeln!(out, "  delivery  {}", self.delivery);
        let _ = writeln!(out, "  fan-out   {}", self.fanout);
        let _ = writeln!(out, "  reply     {}", self.ack);
        let _ = writeln!(
            out,
            "  delivered {} of {} expected; lost {}, duplicated {}, subscribers disagreeing on order {}, unacknowledged {}",
            v.deliveries,
            v.expected_deliveries,
            v.lost,
            v.duplicated,
            v.disagreeing,
            v.unacknowledged
        );
        let _ = writeln!(
            out,
            "  arrived after a higher seq (apps order by seq; not judged): {}",
            v.arrived_out_of_seq
        );
        let _ = writeln!(
            out,
            "  errors: refused {} {:?}, failed connections {}, dropped {}, loadgen backlog {}, unanswered {}",
            c.refused, c.errors, c.failed, c.dropped, c.backlogged, self.unanswered
        );
        let m = &self.memory;
        let _ = writeln!(
            out,
            "  server memory: baseline {}, connected {}, peak {}; per connection {}",
            mib(m.baseline_rss),
            mib(m.connected_rss),
            mib(m.peak_rss),
            m.per_connection.map_or_else(
                || "n/a".to_owned(),
                |b| format!("{:.1} KiB", b as f64 / 1024.0)
            )
        );
        let _ = writeln!(
            out,
            "  server CPU: idle {}; sending {}",
            cpu(self.cpu.idle),
            cpu(self.cpu.sending)
        );
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::stats::Latencies;

    /// Findings of a run that delivered nothing.
    pub(crate) fn findings() -> Findings {
        let none = Summary::of(&Latencies::default().merged());
        Findings {
            shape: Shape {
                server: "http://127.0.0.1:7450".into(),
                connections: 2,
                workspaces: 1,
                channels: 1,
                subscribers_per_channel: 2.0,
                target_rate: 1.0,
                achieved_rate: 1.0,
                send_seconds: 1.0,
                connect_seconds: 0.1,
            },
            delivery: none,
            fanout: none,
            ack: none,
            counts: crate::shared::Shared::new("t".into(), 0).counts(),
            unanswered: 0,
            verdict: Verdict::default(),
            memory: Memory::default(),
            cpu: CpuUse::default(),
        }
    }

    /// CI reads `run`'s JSON: its top-level fields and their order stay.
    #[test]
    fn the_run_report_keeps_its_json_shape() {
        let mut report = Report {
            found: findings(),
            budget: Budget {
                max_p99_ms: 100.0,
                max_errors: 0,
            },
            failures: Vec::new(),
            passed: false,
        };
        report.judge();
        assert_eq!(report.failures, ["no message was delivered"]);
        let json = serde_json::to_string_pretty(&report).unwrap();
        let keys: Vec<&str> = json
            .lines()
            .filter_map(|l| l.strip_prefix("  \"")?.split('"').next())
            .collect();
        assert_eq!(
            keys,
            [
                "shape",
                "delivery",
                "fanout",
                "ack",
                "counts",
                "unanswered",
                "verdict",
                "memory",
                "cpu",
                "budget",
                "failures",
                "passed"
            ]
        );
    }
}
