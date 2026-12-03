//! Telemetry for every Kizuna binary: logs, traces and metrics.
//!
//! `tracing` is the only API application code uses (`info!`, `#[instrument]`, spans).
//! This crate wires it to:
//! - stdout: compact human-readable lines, sensitive fields redacted;
//! - OpenTelemetry → OTLP/HTTP (protobuf) → OpenObserve, when an [`Otlp`] target is
//!   configured: spans (traces), events (logs, carrying the active trace ID) and
//!   metrics, all redacted before export (see [`redact`]).
//!
//! Spans always get W3C trace IDs, even with export off, so every response can name
//! its trace. Platform layer: no business knowledge.

pub mod http;
pub mod process;
pub mod redact;

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context as _, Result};
use base64::Engine as _;
use opentelemetry::propagation::{Extractor, TextMapPropagator};
use opentelemetry::trace::{TraceContextExt, TracerProvider as _};
use opentelemetry::{KeyValue, global};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::{Protocol, WithExportConfig, WithHttpConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::{BatchLogProcessor, SdkLoggerProvider};
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::{BatchSpanProcessor, Sampler, SdkTracerProvider};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::Layer as _;
use tracing_subscriber::field::MakeExt as _;
use tracing_subscriber::filter::{LevelFilter, Targets, filter_fn};
use tracing_subscriber::layer::SubscriberExt as _;

pub use process::{ProcessSampler, ProcessStats};

/// What to set up. Built by the binary from its configuration.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `service.name`, e.g. `kizuna`.
    pub service_name: &'static str,
    /// `service.version`, e.g. `0.1.0 (v0.1.0-3-gabc1234)`.
    pub service_version: &'static str,
    /// `deployment.environment.name`, e.g. `dev`.
    pub environment: String,
    /// Log filter, `tracing` target syntax: `info,kizuna=debug`. `RUST_LOG` wins.
    pub log_filter: String,
    /// Fraction of new traces to record (parent decisions are always honoured).
    pub sample_ratio: f64,
    /// Where to export; `None` = stdout only.
    pub otlp: Option<Otlp>,
}

/// An OTLP/HTTP target. OpenObserve: `https://<host>/api/<org>` + basic auth.
#[derive(Clone)]
pub struct Otlp {
    /// Base URL; `/v1/traces`, `/v1/logs` and `/v1/metrics` are appended.
    pub endpoint: String,
    /// Extra request headers (authorization, `stream-name`, …). Never logged.
    pub headers: HashMap<String, String>,
    /// How often metrics are pushed.
    pub metrics_interval: Duration,
}

impl Otlp {
    /// A target authenticated with HTTP basic auth (OpenObserve).
    #[must_use]
    pub fn basic_auth(endpoint: impl Into<String>, user: &str, password: &str) -> Self {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
        Self {
            endpoint: endpoint.into().trim_end_matches('/').to_owned(),
            headers: HashMap::from([("authorization".to_owned(), format!("Basic {token}"))]),
            metrics_interval: Duration::from_secs(10),
        }
    }
}

impl std::fmt::Debug for Otlp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Otlp")
            .field("endpoint", &self.endpoint)
            .field("headers", &redact::REDACTED)
            .field("metrics_interval", &self.metrics_interval)
            .finish()
    }
}

/// Owns the exporters. Keep it alive for the life of the process and call
/// [`Telemetry::shutdown`] (or drop it) **outside** any async runtime: it flushes
/// with a blocking HTTP client.
pub struct Telemetry {
    tracer: SdkTracerProvider,
    logger: Option<SdkLoggerProvider>,
    meter: Option<SdkMeterProvider>,
    exporting: bool,
}

impl Telemetry {
    /// Installs the global `tracing` subscriber and OpenTelemetry providers.
    pub fn init(settings: &Settings) -> Result<Self> {
        let filter: Targets = std::env::var("RUST_LOG")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| settings.log_filter.clone())
            .parse()
            .context("parsing the log filter")?;

        let resource = Resource::builder()
            .with_service_name(settings.service_name)
            .with_attributes([
                KeyValue::new("service.version", settings.service_version),
                KeyValue::new("deployment.environment.name", settings.environment.clone()),
                KeyValue::new("service.instance.id", instance_id()),
            ])
            .build();

        let sampler = Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(
            settings.sample_ratio.clamp(0.0, 1.0),
        )));
        let mut tracer = SdkTracerProvider::builder()
            .with_sampler(sampler)
            .with_resource(resource.clone());
        let mut logger = None;
        let mut meter = None;

        if let Some(otlp) = &settings.otlp {
            // One client for all three exporters. Short timeout: telemetry must never
            // hold the process hostage when OpenObserve is down.
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .context("building the OTLP HTTP client")?;

            let spans = opentelemetry_otlp::SpanExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .with_endpoint(format!("{}/v1/traces", otlp.endpoint))
                .with_headers(otlp.headers.clone())
                .with_http_client(client.clone())
                .build()
                .context("building the OTLP span exporter")?;
            tracer = tracer.with_span_processor(redact::RedactingSpanProcessor(
                BatchSpanProcessor::builder(spans).build(),
            ));

            let logs = opentelemetry_otlp::LogExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .with_endpoint(format!("{}/v1/logs", otlp.endpoint))
                .with_headers(otlp.headers.clone())
                .with_http_client(client.clone())
                .build()
                .context("building the OTLP log exporter")?;
            logger = Some(
                SdkLoggerProvider::builder()
                    .with_resource(resource.clone())
                    .with_log_processor(redact::RedactingLogProcessor::new(
                        BatchLogProcessor::builder(logs).build(),
                    ))
                    .build(),
            );

            let metrics = opentelemetry_otlp::MetricExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .with_endpoint(format!("{}/v1/metrics", otlp.endpoint))
                .with_headers(otlp.headers.clone())
                .with_http_client(client)
                .build()
                .context("building the OTLP metric exporter")?;
            let provider = SdkMeterProvider::builder()
                .with_resource(resource)
                .with_reader(
                    PeriodicReader::builder(metrics)
                        .with_interval(otlp.metrics_interval)
                        .build(),
                )
                .build();
            global::set_meter_provider(provider.clone());
            meter = Some(provider);
        }

        let tracer = tracer.build();
        // Spans only: events travel as OTLP logs carrying the trace ID, so copying them
        // into spans as span events would ship every log line twice.
        let trace_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer.tracer(settings.service_name))
            .with_threads(false)
            .with_location(false)
            .with_filter(filter_fn(|meta| meta.is_span()));

        let log_layer = logger.as_ref().map(|provider| {
            // Never feed the exporter's own HTTP stack back into the exporter.
            OpenTelemetryTracingBridge::new(provider).with_filter(no_export_loop())
        });

        let stdout_layer = tracing_subscriber::fmt::layer()
            .compact()
            .with_target(true)
            .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
            .fmt_fields(
                tracing_subscriber::fmt::format::debug_fn(|w, field, value| {
                    if field.name() == "message" {
                        write!(w, "{value:?}")
                    } else if redact::is_sensitive(field.name()) {
                        write!(w, "{field}={}", redact::REDACTED)
                    } else {
                        write!(w, "{field}={value:?}")
                    }
                })
                .delimited(" "),
            );

        let subscriber = tracing_subscriber::registry()
            .with(filter)
            .with(trace_layer)
            .with(log_layer)
            .with(stdout_layer);
        tracing::subscriber::set_global_default(subscriber)
            .context("a global tracing subscriber is already installed")?;

        Ok(Self {
            tracer,
            logger,
            meter,
            exporting: settings.otlp.is_some(),
        })
    }

    /// Whether telemetry leaves the process (an OTLP target is configured).
    #[must_use]
    pub fn exporting(&self) -> bool {
        self.exporting
    }

    /// Flushes and stops the exporters. Blocking: call outside async runtimes.
    pub fn shutdown(self) {
        drop(self);
    }
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        // Errors here can only be reported to stderr: the subscriber is going away.
        if let Err(e) = self.tracer.shutdown() {
            eprintln!("telemetry: flushing traces: {e}");
        }
        if let Some(logger) = &self.logger
            && let Err(e) = logger.shutdown()
        {
            eprintln!("telemetry: flushing logs: {e}");
        }
        if let Some(meter) = &self.meter
            && let Err(e) = meter.shutdown()
        {
            eprintln!("telemetry: flushing metrics: {e}");
        }
    }
}

fn no_export_loop() -> Targets {
    Targets::new()
        .with_default(LevelFilter::TRACE)
        .with_target("hyper", LevelFilter::OFF)
        .with_target("hyper_util", LevelFilter::OFF)
        .with_target("h2", LevelFilter::OFF)
        .with_target("reqwest", LevelFilter::OFF)
        .with_target("opentelemetry", LevelFilter::OFF)
        .with_target("opentelemetry_sdk", LevelFilter::OFF)
        .with_target("opentelemetry_otlp", LevelFilter::OFF)
        .with_target("opentelemetry_http", LevelFilter::OFF)
}

fn instance_id() -> String {
    let host = sysinfo::System::host_name().unwrap_or_else(|_| "unknown-host".to_owned());
    format!("{host}-{}", std::process::id())
}

/// The W3C trace ID (32 hex chars) of `span`, if it is being traced.
#[must_use]
pub fn trace_id(span: &tracing::Span) -> Option<String> {
    let context = span.context();
    let span_ref = context.span();
    let sc = span_ref.span_context();
    sc.is_valid().then(|| sc.trace_id().to_string())
}

/// Makes `span` continue the caller's trace from W3C `traceparent`/`tracestate`
/// headers. Malformed or missing headers leave `span` as a new root.
pub fn continue_trace(span: &tracing::Span, traceparent: Option<&str>, tracestate: Option<&str>) {
    if traceparent.is_none() {
        return;
    }
    let parent = TraceContextPropagator::new().extract(&W3cHeaders {
        traceparent,
        tracestate,
    });
    if parent.span().span_context().is_valid() {
        // Only fails if the span is already started, which callers never do.
        let _ = span.set_parent(parent);
    }
}

struct W3cHeaders<'a> {
    traceparent: Option<&'a str>,
    tracestate: Option<&'a str>,
}

impl Extractor for W3cHeaders<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        match key {
            "traceparent" => self.traceparent,
            "tracestate" => self.tracestate,
            _ => None,
        }
    }

    fn keys(&self) -> Vec<&str> {
        vec!["traceparent", "tracestate"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::layer::SubscriberExt;

    fn with_tracing<T>(f: impl FnOnce() -> T) -> T {
        let provider = SdkTracerProvider::builder().build();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
        tracing::subscriber::with_default(subscriber, f)
    }

    #[test]
    fn spans_get_trace_ids_even_without_export() {
        let id = with_tracing(|| trace_id(&tracing::info_span!("request")));
        let id = id.expect("span should have a trace id");
        assert_eq!(id.len(), 32);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn continues_a_w3c_traceparent() {
        let id = with_tracing(|| {
            let span = tracing::info_span!("request");
            continue_trace(
                &span,
                Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"),
                None,
            );
            trace_id(&span)
        });
        assert_eq!(id.as_deref(), Some("4bf92f3577b34da6a3ce929d0e0e4736"));
    }

    #[test]
    fn malformed_traceparent_starts_a_new_trace() {
        let id = with_tracing(|| {
            let span = tracing::info_span!("request");
            continue_trace(&span, Some("garbage"), None);
            trace_id(&span)
        });
        assert!(id.is_some_and(|id| id != "4bf92f3577b34da6a3ce929d0e0e4736"));
    }

    #[test]
    fn otlp_debug_never_shows_credentials() {
        let otlp = Otlp::basic_auth("https://observe.example/api/default/", "root@x", "hunter2");
        assert_eq!(otlp.endpoint, "https://observe.example/api/default");
        let dbg = format!("{otlp:?}");
        assert!(!dbg.contains("hunter2") && !dbg.contains("Basic"), "{dbg}");
    }
}
