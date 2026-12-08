//! Dashboards and alerts as code (docs/02 §13): the JSON in
//! `deploy/openobserve/{dashboards,destinations,alerts}` is built into the
//! binary and applied by `kizuna doctor --apply-observability`.
//!
//! Applying is idempotent: a dashboard is matched by title, a destination
//! and an alert by name; an existing one is replaced, a missing one created.
//! Edits made in the OpenObserve UI are overwritten, so change the JSON.
//!
//! Alerts are emailed (the `{alert_email}` in a destination) to
//! `[openobserve] alert_email`, else to the OpenObserve account kizuna signs
//! in with: OpenObserve only emails members of its organisation, and that
//! account always is one. The address is never printed.

use anyhow::{Context, Result, bail};
use kizuna_config::OpenObserveConfig;
use serde_json::Value;

/// `(file, JSON)` of every dashboard.
pub const DASHBOARDS: &[(&str, &str)] = &[
    (
        "runtime.json",
        include_str!("../../../deploy/openobserve/dashboards/runtime.json"),
    ),
    (
        "authz.json",
        include_str!("../../../deploy/openobserve/dashboards/authz.json"),
    ),
    (
        "backups.json",
        include_str!("../../../deploy/openobserve/dashboards/backups.json"),
    ),
    (
        "jobs.json",
        include_str!("../../../deploy/openobserve/dashboards/jobs.json"),
    ),
    (
        "events.json",
        include_str!("../../../deploy/openobserve/dashboards/events.json"),
    ),
];

/// `(file, JSON)` of every alert destination; `{alert_email}` is filled in.
pub const DESTINATIONS: &[(&str, &str)] = &[(
    "operators-email.json",
    include_str!("../../../deploy/openobserve/destinations/operators-email.json"),
)];

/// `(file, JSON)` of every alert.
pub const ALERTS: &[(&str, &str)] = &[
    (
        "task-down.json",
        include_str!("../../../deploy/openobserve/alerts/task-down.json"),
    ),
    (
        "authz-relay-stuck.json",
        include_str!("../../../deploy/openobserve/alerts/authz-relay-stuck.json"),
    ),
    (
        "backup-stale.json",
        include_str!("../../../deploy/openobserve/alerts/backup-stale.json"),
    ),
    (
        "backup-verify-stale.json",
        include_str!("../../../deploy/openobserve/alerts/backup-verify-stale.json"),
    ),
    (
        "backup-jobs-silent.json",
        include_str!("../../../deploy/openobserve/alerts/backup-jobs-silent.json"),
    ),
    (
        "wal-archive-lag.json",
        include_str!("../../../deploy/openobserve/alerts/wal-archive-lag.json"),
    ),
    (
        "offsite-copy-stale.json",
        include_str!("../../../deploy/openobserve/alerts/offsite-copy-stale.json"),
    ),
    (
        "offsite-budget.json",
        include_str!("../../../deploy/openobserve/alerts/offsite-budget.json"),
    ),
    (
        "jobs-discarded.json",
        include_str!("../../../deploy/openobserve/alerts/jobs-discarded.json"),
    ),
    (
        "events-relay-stuck.json",
        include_str!("../../../deploy/openobserve/alerts/events-relay-stuck.json"),
    ),
    (
        "erasure-overdue.json",
        include_str!("../../../deploy/openobserve/alerts/erasure-overdue.json"),
    ),
];

struct Api {
    http: reqwest::Client,
    base: String,
    org: String,
    user: String,
    password: String,
}

impl Api {
    fn new(cfg: &OpenObserveConfig) -> Result<Self> {
        let Some((user, password)) = &cfg.credentials else {
            bail!("[openobserve] user_secret and password_secret are needed to apply dashboards");
        };
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
                .build()
                .context("building HTTP client")?,
            base: cfg.url.trim_end_matches('/').to_owned(),
            org: cfg.org.clone(),
            user: user.expose().to_owned(),
            password: password.expose().to_owned(),
        })
    }

    /// `base` + `path`, with `query` encoded.
    fn url(&self, path: &str, query: &[(&str, &str)]) -> Result<reqwest::Url> {
        reqwest::Url::parse_with_params(&format!("{}{path}", self.base), query)
            .with_context(|| format!("[openobserve] url {} is not a URL", self.base))
    }

    async fn send(&self, request: reqwest::RequestBuilder, what: &str) -> Result<Value> {
        let response = request
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .with_context(|| format!("{what}: OpenObserve unreachable"))?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let message = body
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("no message");
            let detail = body
                .get("error_detail")
                .and_then(Value::as_str)
                .map(|d| format!(" ({d})"))
                .unwrap_or_default();
            bail!("{what}: OpenObserve answered {status}: {message}{detail}");
        }
        Ok(body)
    }

    async fn dashboard(&self, file: &str, json: &str) -> Result<String> {
        let body: Value =
            serde_json::from_str(json).with_context(|| format!("parsing dashboard {file}"))?;
        let title = body["title"]
            .as_str()
            .context("a dashboard needs a title")?;
        let list = self
            .send(
                self.http.get(self.url(
                    &format!("/api/{org}/dashboards", org = self.org),
                    &[("title", title)],
                )?),
                "listing dashboards",
            )
            .await?;
        let existing = list["dashboards"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["title"].as_str() == Some(title));
        match existing {
            Some(d) => {
                let id = d["dashboard_id"].as_str().unwrap_or_default();
                let folder = d["folder_id"].as_str().unwrap_or("default");
                let hash = d["hash"].as_str().unwrap_or_default();
                self.send(
                    self.http
                        .put(self.url(
                            &format!("/api/{org}/dashboards/{id}", org = self.org),
                            &[("folder", folder), ("hash", hash)],
                        )?)
                        .json(&body),
                    &format!("updating dashboard {title}"),
                )
                .await?;
                Ok(format!("dashboard {title}: updated"))
            }
            None => {
                self.send(
                    self.http
                        .post(self.url(&format!("/api/{org}/dashboards", org = self.org), &[])?)
                        .json(&body),
                    &format!("creating dashboard {title}"),
                )
                .await?;
                Ok(format!("dashboard {title}: created"))
            }
        }
    }

    /// Whether `url` exists (200) or not (404); anything else is an error.
    async fn exists(&self, url: reqwest::Url, what: &str) -> Result<bool> {
        let response = self
            .http
            .get(url)
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .with_context(|| format!("{what}: OpenObserve unreachable"))?;
        match response.status() {
            s if s.is_success() => Ok(true),
            reqwest::StatusCode::NOT_FOUND => Ok(false),
            s => bail!("{what}: OpenObserve answered {s}"),
        }
    }

    async fn destination(&self, file: &str, json: &str, email: &str) -> Result<String> {
        // Filled in as a JSON string, so any address stays one value.
        let quoted = serde_json::to_string(email)?;
        let body: Value = serde_json::from_str(&json.replace("\"{alert_email}\"", &quoted))
            .with_context(|| format!("parsing destination {file}"))?;
        let name = body["name"]
            .as_str()
            .context("a destination needs a name")?
            .to_owned();
        let one = self.url(
            &format!("/api/{org}/alerts/destinations/{name}", org = self.org),
            &[],
        )?;
        if self.exists(one.clone(), "reading destinations").await? {
            self.send(
                self.http.put(one).json(&body),
                &format!("updating destination {name}"),
            )
            .await?;
            Ok(format!("destination {name}: updated"))
        } else {
            self.send(
                self.http
                    .post(self.url(
                        &format!("/api/{org}/alerts/destinations", org = self.org),
                        &[],
                    )?)
                    .json(&body),
                &format!("creating destination {name}"),
            )
            .await?;
            Ok(format!("destination {name}: created"))
        }
    }

    async fn alert(&self, file: &str, json: &str, emailed: bool) -> Result<String> {
        let mut body: Value =
            serde_json::from_str(json).with_context(|| format!("parsing alert {file}"))?;
        if !emailed {
            // No destination to send to: incidents in the UI only.
            body["destinations"] = Value::Array(Vec::new());
            body["creates_incident"] = Value::Bool(true);
        }
        let name = body["name"]
            .as_str()
            .context("an alert needs a name")?
            .to_owned();
        let list = self
            .send(
                self.http.get(self.url(
                    &format!("/api/v2/{org}/alerts", org = self.org),
                    &[("alert_name_substring", name.as_str())],
                )?),
                "listing alerts",
            )
            .await?;
        let existing = list["list"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a["name"].as_str() == Some(name.as_str()));
        match existing {
            Some(a) => {
                let id = a["alert_id"].as_str().unwrap_or_default().to_owned();
                let folder = a["folder_id"].as_str().unwrap_or("default");
                body["id"] = Value::String(id.clone());
                self.send(
                    self.http
                        .put(self.url(
                            &format!("/api/v2/{org}/alerts/{id}", org = self.org),
                            &[("folder", folder)],
                        )?)
                        .json(&body),
                    &format!("updating alert {name}"),
                )
                .await?;
                Ok(format!("alert {name}: updated"))
            }
            None => {
                self.send(
                    self.http
                        .post(self.url(&format!("/api/v2/{org}/alerts", org = self.org), &[])?)
                        .json(&body),
                    &format!("creating alert {name}"),
                )
                .await?;
                Ok(format!("alert {name}: created"))
            }
        }
    }
}

impl Api {
    /// The metric streams OpenObserve has data for.
    async fn streams(&self) -> Result<Vec<String>> {
        let list = self
            .send(
                self.http.get(self.url(
                    &format!("/api/{org}/streams", org = self.org),
                    &[("type", "metrics")],
                )?),
                "listing metric streams",
            )
            .await?;
        Ok(list["list"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["name"].as_str().map(str::to_owned))
            .collect())
    }

    /// Streams the dashboards read that OpenObserve has no data for yet.
    async fn missing_streams(&self) -> Result<Vec<String>> {
        let have = self.streams().await?;
        let mut missing = Vec::new();
        for (_, json) in DASHBOARDS {
            let d: Value = serde_json::from_str(json)?;
            for p in d["tabs"][0]["panels"].as_array().into_iter().flatten() {
                for q in p["queries"].as_array().into_iter().flatten() {
                    if let Some(stream) = q["fields"]["stream"].as_str()
                        && !have.iter().any(|h| h == stream)
                        && !missing.iter().any(|m| m == stream)
                    {
                        missing.push(stream.to_owned());
                    }
                }
            }
        }
        Ok(missing)
    }
}

/// Applies every dashboard and alert; prints one line each. `Ok(false)` if
/// any failed (the rest are still applied).
pub async fn apply(cfg: &OpenObserveConfig) -> Result<bool> {
    let api = Api::new(cfg)?;
    println!(
        "applying dashboards and alerts to {} (org {})",
        api.base, api.org
    );
    let mut ok = true;
    for (file, json) in DASHBOARDS {
        report(api.dashboard(file, json).await, &mut ok);
    }
    let recipient = cfg.alert_email.clone().or_else(|| {
        cfg.credentials
            .as_ref()
            .map(|(user, _)| user.expose().to_owned())
    });
    let emailed = match &recipient {
        Some(email) => {
            let mut all = true;
            for (file, json) in DESTINATIONS {
                let result = api.destination(file, json, email).await;
                all &= result.is_ok();
                report(result, &mut ok);
            }
            all
        }
        None => {
            println!("  · no alert recipient: alerts open incidents only");
            false
        }
    };
    // OpenObserve refuses an alert on a stream that has never had data (the
    // off-site ones until off-site is on); such an alert waits for the next
    // run instead of failing this one. If the list can't be read, try them all.
    let have = api.streams().await.ok();
    for (file, json) in ALERTS {
        if let Some(stream) = waiting_for_data(json, have.as_deref()) {
            println!("  · alert {file}: waits for data in {stream}; the next run applies it");
            continue;
        }
        report(api.alert(file, json, emailed).await, &mut ok);
    }
    match api.missing_streams().await {
        Ok(missing) if missing.is_empty() => println!("  every panel has data"),
        Ok(missing) => println!(
            "  · no data yet (appears once used): {}",
            missing.join(", ")
        ),
        Err(e) => println!("  ! could not list metric streams: {e:#}"),
    }
    println!();
    Ok(ok)
}

/// The alert's stream, when OpenObserve is known to have no data in it yet.
fn waiting_for_data(alert: &str, have: Option<&[String]>) -> Option<String> {
    let stream = serde_json::from_str::<Value>(alert).ok()?["stream_name"]
        .as_str()?
        .to_owned();
    (!have?.contains(&stream)).then_some(stream)
}

fn report(result: Result<String>, ok: &mut bool) {
    match result {
        Ok(line) => println!("  ✓ {line}"),
        Err(e) => {
            *ok = false;
            println!("  ✗ {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The metric streams the kernel, the gateway, access, crypto, jobs,
    /// the event bus and compliance export (OpenObserve turns `.` into `_`), and those the backup jobs
    /// push (deploy/backup/metrics.txt, already in OpenObserve's form).
    fn kernel_streams() -> Vec<String> {
        let backups = include_str!("../../../deploy/backup/metrics.txt")
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_owned);
        kizuna_kernel::METRICS
            .iter()
            .chain(crate::gateway::metrics::METRICS.iter())
            .chain(kizuna_module_access::METRICS.iter())
            .chain(kizuna_module_crypto::METRICS.iter())
            .chain(kizuna_module_jobs::METRICS.iter())
            .chain(crate::events::metrics::METRICS.iter())
            .chain(kizuna_module_compliance::METRICS.iter())
            .map(|m| m.replace('.', "_"))
            .chain(backups)
            .collect()
    }

    fn streams_in(promql: &str) -> Vec<&str> {
        promql
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| w.starts_with("kizuna_"))
            .collect()
    }

    fn known(stream: &str, streams: &[String]) -> bool {
        let base = stream
            .strip_suffix("_bucket")
            .or_else(|| stream.strip_suffix("_sum"))
            .or_else(|| stream.strip_suffix("_count"))
            .unwrap_or(stream);
        streams.iter().any(|s| s == stream || s == base)
    }

    #[test]
    fn every_dashboard_panel_reads_a_metric_the_kernel_exports() {
        let streams = kernel_streams();
        for (file, json) in DASHBOARDS {
            let d: Value = serde_json::from_str(json).unwrap();
            assert_eq!(d["version"], 8, "{file}: v8 dashboards only");
            assert!(
                d["title"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("Kizuna · "))
            );
            let panels = d["tabs"][0]["panels"].as_array().unwrap();
            let mut ids = std::collections::HashSet::new();
            for p in panels {
                assert!(
                    ids.insert(p["id"].as_str().unwrap()),
                    "{file}: duplicate panel id"
                );
                for q in p["queries"].as_array().unwrap() {
                    let promql = q["query"].as_str().unwrap();
                    let stream = q["fields"]["stream"].as_str().unwrap();
                    assert!(known(stream, &streams), "{file}: unknown stream {stream}");
                    for s in streams_in(promql) {
                        assert!(known(s, &streams), "{file}: {promql} reads unknown {s}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_alert_waits_only_for_a_stream_known_to_have_no_data() {
        let alert = r#"{"name": "kizuna-x", "stream_name": "kizuna_backup_offsite_bytes"}"#;
        let have = vec!["kizuna_backup_age_seconds".to_owned()];
        assert_eq!(
            waiting_for_data(alert, Some(&have)),
            Some("kizuna_backup_offsite_bytes".to_owned())
        );
        let with_it = vec!["kizuna_backup_offsite_bytes".to_owned()];
        assert_eq!(waiting_for_data(alert, Some(&with_it)), None);
        // The list couldn't be read: apply it and let OpenObserve answer.
        assert_eq!(waiting_for_data(alert, None), None);
    }

    #[test]
    fn every_alert_watches_a_metric_the_kernel_exports() {
        let streams = kernel_streams();
        for (file, json) in ALERTS {
            let a: Value = serde_json::from_str(json).unwrap();
            assert!(a["name"].as_str().is_some_and(|n| n.starts_with("kizuna-")));
            assert!(
                known(a["stream_name"].as_str().unwrap(), &streams),
                "{file}"
            );
            let promql = a["query_condition"]["promql"].as_str().unwrap();
            for s in streams_in(promql) {
                assert!(known(s, &streams), "{file}: {promql} reads unknown {s}");
            }
            assert!(
                a["runbook_url"].as_str().is_some(),
                "{file}: needs a runbook"
            );
            for d in a["destinations"].as_array().unwrap() {
                let known = DESTINATIONS
                    .iter()
                    .any(|(_, json)| serde_json::from_str::<Value>(json).unwrap()["name"] == *d);
                assert!(known, "{file}: unknown destination {d}");
            }
        }
    }
}
