//! Redaction: sensitive field values never leave the process (docs/02-ARCHITECTURE.md §13.3).
//!
//! Applied by key name on every path telemetry takes: stdout logs (field formatter),
//! exported spans and span events ([`RedactingSpanProcessor`]) and exported logs
//! ([`RedactingLogProcessor`]). Message text is not inspected, so secrets must never
//! be interpolated into messages: pass them as fields (or as `kizuna_config::Secret`,
//! whose `Debug` is already `[redacted]`).

use std::time::Duration;

use opentelemetry::logs::{AnyValue, LogRecord as _, Logger as _, LoggerProvider as _};
use opentelemetry::{Context, KeyValue, Value};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::logs::{LogProcessor, SdkLogRecord, SdkLogger, SdkLoggerProvider};
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// What a redacted value is replaced with.
pub const REDACTED: &str = "[redacted]";

/// Whole words (split on non-alphanumerics) that mark a key as sensitive.
const SENSITIVE_WORDS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "pin",
    "secret",
    "token",
    "authorization",
    "cookie",
    "credential",
    "credentials",
    "bearer",
    "email",
    "phone",
];

/// Joined forms that the word split would miss.
const SENSITIVE_COMPOUNDS: &[&str] = &[
    "apikey",
    "api_key",
    "accesskey",
    "access_key",
    "privatekey",
    "private_key",
    "set-cookie",
];

/// Whether a field or attribute named `key` must be redacted.
///
/// Matches whole words, so `pin_hash` and `user.email` are sensitive but `spinner`
/// and `pinned_at` are not.
#[must_use]
pub fn is_sensitive(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    SENSITIVE_COMPOUNDS.iter().any(|c| key.contains(c))
        || key
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| SENSITIVE_WORDS.contains(&word))
}

fn redact_attributes(attributes: &mut [KeyValue]) {
    for kv in attributes {
        if is_sensitive(kv.key.as_str()) {
            kv.value = Value::from(REDACTED);
        }
    }
}

/// Wraps a span processor (normally the batch exporter) and redacts span and
/// span-event attributes before they reach it.
#[derive(Debug)]
pub struct RedactingSpanProcessor<P>(pub P);

impl<P: SpanProcessor> SpanProcessor for RedactingSpanProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.0.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        redact_attributes(&mut span.attributes);
        for event in &mut span.events.events {
            redact_attributes(&mut event.attributes);
        }
        self.0.on_end(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.0.set_resource(resource);
    }
}

/// Wraps a log processor and redacts log-record attributes before they reach it.
///
/// The SDK only lets processors *add* attributes, so a record carrying a sensitive
/// key is rebuilt with the value replaced (rare path; clean records pass untouched).
#[derive(Debug)]
pub struct RedactingLogProcessor<P> {
    inner: P,
    /// Only used to create blank records (`SdkLogRecord` has no public constructor).
    factory: SdkLogger,
    _factory_provider: SdkLoggerProvider,
}

impl<P> RedactingLogProcessor<P> {
    pub fn new(inner: P) -> Self {
        let provider = SdkLoggerProvider::builder().build();
        Self {
            inner,
            factory: provider.logger("kizuna.redaction"),
            _factory_provider: provider,
        }
    }

    fn redacted_copy(&self, record: &SdkLogRecord) -> SdkLogRecord {
        let mut copy = self.factory.create_log_record();
        if let Some(name) = record.event_name() {
            copy.set_event_name(name);
        }
        if let Some(target) = record.target() {
            copy.set_target(target.clone());
        }
        if let Some(ts) = record.timestamp() {
            copy.set_timestamp(ts);
        }
        if let Some(ts) = record.observed_timestamp() {
            copy.set_observed_timestamp(ts);
        }
        if let Some(text) = record.severity_text() {
            copy.set_severity_text(text);
        }
        if let Some(number) = record.severity_number() {
            copy.set_severity_number(number);
        }
        if let Some(body) = record.body() {
            copy.set_body(body.clone());
        }
        if let Some(tc) = record.trace_context() {
            copy.set_trace_context(tc.trace_id, tc.span_id, tc.trace_flags);
        }
        for (key, value) in record.attributes_iter() {
            if is_sensitive(key.as_str()) {
                copy.add_attribute(key.clone(), AnyValue::from(REDACTED));
            } else {
                copy.add_attribute(key.clone(), value.clone());
            }
        }
        copy
    }
}

impl<P: LogProcessor> LogProcessor for RedactingLogProcessor<P> {
    fn emit(&self, record: &mut SdkLogRecord, scope: &opentelemetry::InstrumentationScope) {
        if record
            .attributes_iter()
            .any(|(key, _)| is_sensitive(key.as_str()))
        {
            *record = self.redacted_copy(record);
        }
        self.inner.emit(record, scope);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.inner.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.inner.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.inner.set_resource(resource);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_keys_match_whole_words_and_compounds() {
        for key in [
            "password",
            "user.password",
            "pin",
            "pin_hash",
            "PIN",
            "nats_password",
            "http.request.header.authorization",
            "refresh-token",
            "S3_APP_SECRET_KEY",
            "api_key",
            "apiKey",
            "user.email",
            "set-cookie",
        ] {
            assert!(is_sensitive(key), "{key} should be sensitive");
        }
        for key in [
            "spinner",
            "pinned_at",
            "user_id",
            "http.route",
            "latency_ms",
            "tokens_used_by_model_x",
        ] {
            assert!(!is_sensitive(key), "{key} should not be sensitive");
        }
    }

    #[test]
    fn exported_spans_and_span_events_are_redacted() {
        use opentelemetry::trace::TracerProvider as _;
        use opentelemetry_sdk::trace::{
            InMemorySpanExporter, SdkTracerProvider, SimpleSpanProcessor,
        };
        use tracing_subscriber::layer::SubscriberExt as _;

        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_span_processor(RedactingSpanProcessor(SimpleSpanProcessor::new(
                exporter.clone(),
            )))
            .build();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("login", user_id = 7, pin = "1234");
            let _entered = span.enter();
            tracing::info!(password = "hunter2", attempt = 1, "checking");
        });
        provider.force_flush().unwrap();

        let spans = exporter.get_finished_spans().unwrap();
        let dump = format!("{spans:?}");
        assert!(
            !dump.contains("1234") && !dump.contains("hunter2"),
            "{dump}"
        );
        assert!(dump.contains(REDACTED));
        assert!(
            dump.contains("user_id"),
            "non-sensitive fields stay: {dump}"
        );
    }

    #[test]
    fn exported_logs_are_redacted_and_keep_their_trace() {
        use opentelemetry::trace::TracerProvider as _;
        use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
        use opentelemetry_sdk::logs::{InMemoryLogExporter, SimpleLogProcessor};
        use opentelemetry_sdk::trace::SdkTracerProvider;
        use tracing_subscriber::layer::SubscriberExt as _;

        let exporter = InMemoryLogExporter::default();
        let logs = SdkLoggerProvider::builder()
            .with_log_processor(RedactingLogProcessor::new(SimpleLogProcessor::new(
                exporter.clone(),
            )))
            .build();
        let traces = SdkTracerProvider::builder().build();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(traces.tracer("test")))
            .with(OpenTelemetryTracingBridge::new(&logs));
        let trace_id = tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("request");
            let _entered = span.enter();
            tracing::warn!(
                nats_password = "s3cret",
                user_email = "a@b.c",
                attempt = 2,
                "login failed"
            );
            crate::trace_id(&span)
        });
        logs.force_flush().unwrap();

        let emitted = exporter.get_emitted_logs().unwrap();
        assert_eq!(emitted.len(), 1);
        let record = &emitted[0].record;
        let dump = format!("{record:?}");
        assert!(
            !dump.contains("s3cret") && !dump.contains("a@b.c"),
            "{dump}"
        );
        assert!(dump.contains("attempt"), "{dump}");
        assert_eq!(
            record.trace_context().map(|t| t.trace_id.to_string()),
            trace_id,
            "the log keeps the request's trace id"
        );
    }
}
