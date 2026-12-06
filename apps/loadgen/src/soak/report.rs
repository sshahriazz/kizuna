//! What a soak found, and its gate. The run's findings (latency is live
//! deliveries only; catch-up is counted apart) plus how the sessions
//! recovered. It passes when nothing was lost, duplicated or out of order,
//! nothing went wrong but connections being lost, and every session was
//! connected again at the end.

use std::fmt::Write as _;

use serde::Serialize;

use super::session::Stats;
use crate::report::Findings;

/// How the sessions recovered.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Recovery {
    /// Times a session came back, in all.
    pub reconnects: u64,
    /// The most times one session came back.
    pub most_reconnects: u32,
    /// Sessions that came back at least once.
    pub sessions_reconnected: usize,
    /// Reconnects the server resumed (what was missed replayed, 2.4).
    pub resumed: u64,
    /// Reconnects it couldn't resume, caught up by resync instead.
    pub resynced: u64,
    /// Resyncs while connected (`Control.Resync`: a session fell behind).
    pub resynced_live: u64,
    /// Channels a resync said to read again from history.
    pub reloads: u64,
    /// Messages delivered by catch-up (resync), not live.
    pub caught_up: u64,
    /// Messages heard both live and by catch-up, kept once.
    pub overlaps: u64,
    /// Sends that went again after a reconnect (same idempotency key).
    pub resent_after_reconnect: u64,
    /// Sends that went again after a retryable refusal (same key).
    pub retried_after_refusal: u64,
    /// The longest time one session was away, in milliseconds.
    pub longest_away_ms: f64,
    /// Sessions not connected when the run stopped.
    pub not_connected_at_end: usize,
    /// Sessions the server ended for good (signed out, update required),
    /// with why (the first few).
    pub ended: usize,
    pub ended_why: Vec<String>,
}

impl Recovery {
    #[must_use]
    pub fn of(stats: &[Stats]) -> Self {
        let mut r = Self::default();
        let mut longest = std::time::Duration::ZERO;
        for s in stats {
            r.reconnects += u64::from(s.reconnects);
            r.most_reconnects = r.most_reconnects.max(s.reconnects);
            r.sessions_reconnected += usize::from(s.reconnects > 0);
            r.resumed += s.recovered.resumed;
            r.resynced += s.recovered.resynced;
            r.resynced_live += s.recovered.resynced_live;
            r.reloads += s.recovered.reloads;
            r.caught_up += s.recovered.caught_up;
            r.overlaps += s.recovered.overlaps;
            r.resent_after_reconnect += s.recovered.resent;
            r.retried_after_refusal += s.recovered.retried;
            longest = longest.max(s.longest_away);
            r.not_connected_at_end += usize::from(!s.connected_at_end);
            if let Some(why) = &s.ended {
                r.ended += 1;
                if r.ended_why.len() < 5 {
                    r.ended_why.push(why.clone());
                }
            }
        }
        r.longest_away_ms = longest.as_secs_f64() * 1_000.0;
        r
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SoakReport {
    #[serde(flatten)]
    pub found: Findings,
    pub recovery: Recovery,
    /// The grace at the end for late catch-up, in seconds.
    pub settle_seconds: f64,
    /// Why the soak failed (empty: it passed).
    pub failures: Vec<String>,
    pub passed: bool,
}

impl SoakReport {
    /// Judges the soak, filling `failures` and `passed`.
    pub fn judge(&mut self) {
        let found = &self.found;
        let mut f = Vec::new();
        if found.counts.deliveries == 0 {
            f.push("no message was delivered".to_owned());
        }
        f.extend(found.ledger_failures());
        let c = &found.counts;
        let r = &self.recovery;
        let ended = r.ended as u64;
        let errors = c.refused + c.failed + c.backlogged + found.unanswered + ended;
        if errors > 0 {
            f.push(format!(
                "{errors} errors other than lost connections (refused {} {:?}, failed connections {}, loadgen backlog {}, unanswered {}, sessions the server ended {ended})",
                c.refused, c.errors, c.failed, c.backlogged, found.unanswered
            ));
        }
        if r.not_connected_at_end > 0 {
            f.push(format!(
                "{} sessions not connected at the end",
                r.not_connected_at_end
            ));
        }
        self.passed = f.is_empty();
        self.failures = f;
    }

    /// The human summary.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut out = self.found.lines();
        let r = &self.recovery;
        let _ = writeln!(
            out,
            "  recovery: {} reconnects ({} sessions, at most {} for one); longest away {:.1} s; not connected at the end {}",
            r.reconnects,
            r.sessions_reconnected,
            r.most_reconnects,
            r.longest_away_ms / 1_000.0,
            r.not_connected_at_end
        );
        let _ = writeln!(
            out,
            "  resumed {}, resynced {} (and {} while connected; {} channels reloaded)",
            r.resumed, r.resynced, r.resynced_live, r.reloads
        );
        let _ = writeln!(
            out,
            "  caught up by resync {} (also heard live {}); sent again after a reconnect {}, after a refusal {}",
            r.caught_up, r.overlaps, r.resent_after_reconnect, r.retried_after_refusal
        );
        for why in &r.ended_why {
            let _ = writeln!(out, "  ended by the server: {why}");
        }
        if self.passed {
            let _ = writeln!(
                out,
                "✓ soak held: nothing lost, duplicated or out of order; nothing failed but connections; every session back"
            );
        } else {
            for why in &self.failures {
                let _ = writeln!(out, "✗ {why}");
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::Recovered;
    use crate::report::tests::findings;
    use std::time::Duration;

    fn soaked(found: Findings, stats: &[Stats]) -> SoakReport {
        let mut r = SoakReport {
            found,
            recovery: Recovery::of(stats),
            settle_seconds: 10.0,
            failures: Vec::new(),
            passed: false,
        };
        r.judge();
        r
    }

    fn back(reconnects: u32, away_ms: u64) -> Stats {
        Stats {
            reconnects,
            longest_away: Duration::from_millis(away_ms),
            recovered: Recovered {
                caught_up: 3,
                overlaps: 1,
                resent: 1,
                retried: 2,
                resumed: 2,
                resynced: 1,
                resynced_live: 1,
                reloads: 0,
            },
            connected_at_end: true,
            ended: None,
        }
    }

    #[test]
    fn lost_connections_alone_pass_and_are_summed() {
        let mut found = findings();
        found.counts.deliveries = 10;
        found.counts.dropped = 4;
        let r = soaked(found, &[back(3, 5_200), back(1, 300), back(0, 0)]);
        assert!(r.passed, "{:?}", r.failures);
        let rec = &r.recovery;
        assert_eq!((rec.reconnects, rec.most_reconnects), (4, 3));
        assert_eq!(rec.sessions_reconnected, 2);
        assert_eq!((rec.caught_up, rec.overlaps), (9, 3));
        assert_eq!(
            (rec.resent_after_reconnect, rec.retried_after_refusal),
            (3, 6)
        );
        assert_eq!(
            (rec.resumed, rec.resynced, rec.resynced_live, rec.reloads),
            (6, 3, 3, 0)
        );
        assert!((rec.longest_away_ms - 5_200.0).abs() < 1e-6);
        assert!(r.summary().contains("✓ soak held"));
    }

    #[test]
    fn errors_loss_and_sessions_still_away_fail() {
        let mut found = findings();
        found.counts.deliveries = 10;
        found.verdict.lost = 1;
        found.verdict.disagreeing = 1;
        found.counts.refused = 1;
        let mut away = back(1, 100);
        away.connected_at_end = false;
        let mut ended = back(0, 0);
        ended.ended = Some("SignedOut".into());
        let r = soaked(found, &[away, ended]);
        assert!(!r.passed);
        assert_eq!(r.failures.len(), 4, "{:?}", r.failures);
        assert!(r.failures[2].starts_with("2 errors"), "{:?}", r.failures);
        assert_eq!(r.failures[3], "1 sessions not connected at the end");
        let nothing = soaked(findings(), &[back(0, 0)]);
        assert_eq!(nothing.failures, ["no message was delivered"]);
    }
}
