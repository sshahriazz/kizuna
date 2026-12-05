//! `kizuna doctor`: check every dependency once and explain what is wrong.

use kizuna_health::{Monitor, Outcome};

/// Runs all probes once, prints a table, returns `true` if the node could start.
pub async fn run(monitor: &Monitor) -> bool {
    let results = monitor.run_once().await;
    println!("kizuna doctor · {}\n", kizuna_build_info::LONG_VERSION);
    let mut required_failing = 0;
    let mut optional_failing = 0;
    for r in &results {
        let (mark, detail) = match &r.outcome {
            Outcome::Ok(d) => ("✓", d.as_str()),
            Outcome::Failing(d) if r.required => {
                required_failing += 1;
                ("✗", d.as_str())
            }
            Outcome::Failing(d) => {
                optional_failing += 1;
                ("!", d.as_str())
            }
            Outcome::Pending => ("…", "not checked"),
        };
        let kind = if r.required { "required" } else { "optional" };
        let ms = r
            .latency
            .map_or_else(String::new, |d| format!("{} ms", d.as_millis()));
        println!("  {mark} {:<12} {kind:<9} {ms:>7}  {detail}", r.name);
    }
    println!();
    match (required_failing, optional_failing) {
        (0, 0) => println!("ready: every dependency is healthy"),
        (0, n) => println!("degraded: {n} optional dependency(ies) failing; the server can start"),
        (n, _) => println!(
            "NOT ready: {n} required dependency(ies) failing; `kizuna serve` would report 503"
        ),
    }
    required_failing == 0
}

/// The backups section of `kizuna doctor` (slice 2.11): how old the newest
/// backups are, read back from the metrics the backup jobs push to
/// OpenObserve (`deploy/backup/metrics.txt`). Informational only: it never
/// changes the exit code, and off-site being off is a state, not a failure.
///
/// Called from main.rs's `doctor()`, after `doctor::run`.
pub mod backups {
    use std::fmt::Write as _;
    use std::time::Duration;

    use anyhow::{Context, Result, bail};
    use kizuna_config::OpenObserveConfig;
    use serde_json::Value;

    /// A backup older than this is stale (the backup-stale alert's 26 h).
    pub const STALE_SECS: f64 = 26.0 * 3600.0;
    /// WAL waiting longer than this pages (the wal-archive-lag alert).
    pub const WAL_LAG_SECS: f64 = 300.0;
    /// What the jobs report for "never": an age no threshold tolerates.
    const NEVER_SECS: f64 = 999_999_999.0;

    /// The instant queries the section reads. `last_over_time` over an hour,
    /// because the jobs push some figures only every 5 or 60 minutes.
    pub const QUERIES: [(&str, &str); 4] = [
        (
            "ages",
            "max by (repo, kind) (last_over_time(kizuna_backup_age_seconds[1h]))",
        ),
        (
            "wal",
            "max(last_over_time(kizuna_backup_wal_archive_lag_seconds[1h]))",
        ),
        (
            "offsite",
            "max by (part) (last_over_time(kizuna_backup_offsite_enabled[1h]))",
        ),
        (
            "copies",
            "max by (set) (last_over_time(kizuna_backup_offsite_copy_age_seconds[1h]))",
        ),
    ];

    /// One series of an instant-query answer: its labels and value.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Sample {
        pub labels: Vec<(String, String)>,
        pub value: f64,
    }

    impl Sample {
        fn label(&self, name: &str) -> &str {
            self.labels
                .iter()
                .find(|(k, _)| k == name)
                .map_or("", |(_, v)| v.as_str())
        }
    }

    /// The `data.result` vector of a Prometheus-style instant-query answer.
    pub fn parse(body: &Value) -> Result<Vec<Sample>> {
        if body["status"].as_str() != Some("success") {
            bail!(
                "query failed: {}",
                body["error"].as_str().unwrap_or("no error message")
            );
        }
        let mut out = Vec::new();
        for r in body["data"]["result"].as_array().into_iter().flatten() {
            // Sorted by name: serde_json's map order depends on whether some
            // crate in the build turns on its `preserve_order` feature.
            let mut labels: Vec<(String, String)> = r["metric"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, _)| k.as_str() != "__name__")
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect();
            labels.sort();
            let value = r["value"][1]
                .as_str()
                .and_then(|v| v.parse::<f64>().ok())
                .context("a result without a numeric value")?;
            out.push(Sample { labels, value });
        }
        Ok(out)
    }

    /// "42 s", "3.5 h", "2.1 d", or "never".
    pub fn age(secs: f64) -> String {
        if secs >= NEVER_SECS {
            "never".to_owned()
        } else if secs < 120.0 {
            format!("{secs:.0} s")
        } else if secs < 2.0 * 3600.0 {
            format!("{:.0} min", secs / 60.0)
        } else if secs < 48.0 * 3600.0 {
            format!("{:.1} h", secs / 3600.0)
        } else {
            format!("{:.1} d", secs / 86400.0)
        }
    }

    fn repo_name(repo: &str) -> &str {
        match repo {
            "1" => "repo1 (SeaweedFS)",
            "2" => "repo2 (R2 off-site)",
            "openbao-snapshot" => "OpenBao snapshot",
            other => other,
        }
    }

    /// The section's lines, from the four answers in [`QUERIES`] order.
    pub fn render(
        ages: &[Sample],
        wal: &[Sample],
        offsite: &[Sample],
        copies: &[Sample],
    ) -> Vec<String> {
        let mut lines = Vec::new();
        if ages.is_empty() && wal.is_empty() {
            lines.push(
                "  ! no backup metrics in the last hour: kizuna-db's pgbackrest service and kizuna-backup \
                 aren't reporting (not deployed yet, or down)"
                    .to_owned(),
            );
            return lines;
        }
        let mut repos: Vec<&str> = ages.iter().map(|s| s.label("repo")).collect();
        repos.sort_unstable();
        repos.dedup();
        for repo in repos {
            let of = |kind: &str| {
                ages.iter()
                    .find(|s| s.label("repo") == repo && s.label("kind") == kind)
                    .map(|s| s.value)
            };
            let Some(any) = of("any") else { continue };
            let mark = if any > STALE_SECS { "✗" } else { "✓" };
            let mut line = format!("  {mark} {:<22} last {}", repo_name(repo), age(any));
            if let Some(full) = of("full") {
                let _ = write!(line, ", full {}", age(full));
            }
            if any > STALE_SECS {
                line.push_str("  (stale: over 26 h)");
            }
            lines.push(line);
        }
        if let Some(lag) = wal.first().map(|s| s.value) {
            let mark = if lag > WAL_LAG_SECS { "✗" } else { "✓" };
            lines.push(format!(
                "  {mark} {:<22} oldest segment waiting {}",
                "WAL archiving",
                age(lag)
            ));
        }
        let on = |part: &str| {
            offsite
                .iter()
                .any(|s| s.label("part") == part && s.value >= 1.0)
        };
        match (on("pgbackrest"), on("copies")) {
            (false, false) => lines.push(format!(
                "  - {:<22} not configured: backups stay on this server (deploy/backup/README.md \"Off-site\")",
                "off-site"
            )),
            (pg, cp) => {
                let mut sets: Vec<String> = copies
                    .iter()
                    .map(|s| format!("{} {}", s.label("set"), age(s.value)))
                    .collect();
                sets.sort();
                let stale = copies.iter().any(|s| s.value > STALE_SECS);
                lines.push(format!(
                    "  {} {:<22} pgBackRest repo2 {}, copies {}{}",
                    if stale { "✗" } else { "✓" },
                    "off-site (R2)",
                    if pg { "on" } else { "off" },
                    if cp { "on" } else { "off" },
                    if sets.is_empty() { String::new() } else { format!(": {}", sets.join(", ")) },
                ));
            }
        }
        lines
    }

    async fn query(
        http: &reqwest::Client,
        cfg: &OpenObserveConfig,
        promql: &str,
    ) -> Result<Vec<Sample>> {
        let url = reqwest::Url::parse_with_params(
            &format!(
                "{}/api/{}/prometheus/api/v1/query",
                cfg.url.trim_end_matches('/'),
                cfg.org
            ),
            &[("query", promql)],
        )
        .context("[openobserve] url is not a URL")?;
        let mut request = http.get(url);
        if let Some((user, password)) = &cfg.credentials {
            request = request.basic_auth(user.expose(), Some(password.expose()));
        }
        let response = request.send().await.context("OpenObserve unreachable")?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            bail!("OpenObserve answered {status}");
        }
        parse(&body)
    }

    /// Prints the backups section. Never fails the doctor run.
    pub async fn report(cfg: &OpenObserveConfig) {
        println!("\nbackups (from OpenObserve; informational, doesn't change the exit code)");
        if cfg.credentials.is_none() {
            println!("  - not checked: [openobserve] credentials are not configured");
            return;
        }
        let http = match reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
            .build()
        {
            Ok(http) => http,
            Err(e) => {
                println!("  - not checked: {e}");
                return;
            }
        };
        let mut answers = Vec::with_capacity(QUERIES.len());
        for (name, promql) in QUERIES {
            match query(&http, cfg, promql).await {
                Ok(samples) => answers.push(samples),
                Err(e) => {
                    println!("  - not checked ({name}): {e:#}");
                    return;
                }
            }
        }
        for line in render(&answers[0], &answers[1], &answers[2], &answers[3]) {
            println!("{line}");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        fn s(labels: &[(&str, &str)], value: f64) -> Sample {
            Sample {
                labels: labels
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
                value,
            }
        }

        #[test]
        fn doctor_backups_parses_an_instant_query_answer() {
            let body = json!({
                "status": "success",
                "data": {"resultType": "vector", "result": [
                    {"metric": {"__name__": "x", "repo": "1", "kind": "any"}, "value": [1_765_000_000, "3600"]},
                    {"metric": {"repo": "openbao-snapshot", "kind": "any"}, "value": [1_765_000_000, "999999999"]}
                ]}
            });
            let got = parse(&body).unwrap();
            assert_eq!(got.len(), 2);
            assert_eq!(got[0], s(&[("kind", "any"), ("repo", "1")], 3600.0));
            assert!(parse(&json!({"status": "error", "error": "bad query"})).is_err());
        }

        #[test]
        fn doctor_backups_formats_ages() {
            assert_eq!(age(42.0), "42 s");
            assert_eq!(age(600.0), "10 min");
            assert_eq!(age(5.0 * 3600.0), "5.0 h");
            assert_eq!(age(3.0 * 86400.0), "3.0 d");
            assert_eq!(age(NEVER_SECS), "never");
        }

        #[test]
        fn doctor_backups_local_only_says_offsite_not_configured() {
            let ages = [
                s(&[("repo", "1"), ("kind", "any")], 3.0 * 3600.0),
                s(&[("repo", "1"), ("kind", "full")], 2.0 * 86400.0),
                s(
                    &[("repo", "openbao-snapshot"), ("kind", "any")],
                    30.0 * 3600.0,
                ),
            ];
            let offsite = [
                s(&[("part", "pgbackrest")], 0.0),
                s(&[("part", "copies")], 0.0),
            ];
            let lines = render(&ages, &[s(&[], 0.0)], &offsite, &[]);
            assert_eq!(lines.len(), 4, "{lines:#?}");
            assert!(lines[0].contains("✓ repo1 (SeaweedFS)") && lines[0].contains("full 2.0 d"));
            assert!(lines[1].contains("✗ OpenBao snapshot") && lines[1].contains("stale"));
            assert!(lines[2].contains("✓ WAL archiving"));
            assert!(lines[3].starts_with("  - off-site") && lines[3].contains("not configured"));
        }

        #[test]
        fn doctor_backups_offsite_on_shows_copies() {
            let ages = [
                s(&[("repo", "1"), ("kind", "any")], 600.0),
                s(&[("repo", "2"), ("kind", "any")], 700.0),
            ];
            let offsite = [
                s(&[("part", "pgbackrest")], 1.0),
                s(&[("part", "copies")], 1.0),
            ];
            let copies = [
                s(&[("set", "ledger")], 3600.0),
                s(&[("set", "files")], 100.0 * 3600.0),
            ];
            let lines = render(&ages, &[], &offsite, &copies);
            assert!(lines.iter().any(|l| l.contains("repo2 (R2 off-site)")));
            let off = lines.last().unwrap();
            assert!(off.contains("✗ off-site (R2)") && off.contains("repo2 on, copies on"));
            assert!(off.contains("files 4.2 d") && off.contains("ledger 60 min"));
        }

        #[test]
        fn doctor_backups_without_metrics_says_so() {
            let lines = render(&[], &[], &[], &[]);
            assert_eq!(lines.len(), 1);
            assert!(lines[0].contains("no backup metrics"));
        }
    }
}
