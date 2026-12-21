//! Desktop logging (ported from v1): prints what GPUI, the kit and the app report through the
//! `log` facade to stderr, so platform problems are visible instead of silent. Never a secret:
//! nothing here logs the session token, and sign-in failures log their reason, not the link.
//!
//! Level: `KIZUNA_LOG` = `error` | `warn` (default) | `info` | `debug` | `trace`.
//!
//! A panic anywhere is logged the same way, at error level, by the app's panic hook (O6), not
//! printed by Rust's default hook: where it happened, and its message only when that is a
//! literal in the code (a formatted one could carry what it formatted: a token, an address).

use std::any::Any;
use std::panic::PanicHookInfo;

use log::{LevelFilter, Log, Metadata, Record};

struct StderrLogger;

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!(
                "kizuna-desktop {:5} {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

/// The level named by `KIZUNA_LOG` (case-insensitive), `warn` if unset or unknown.
#[must_use]
pub fn level_from(value: Option<&str>) -> LevelFilter {
    value
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(LevelFilter::Warn)
}

/// Installs the stderr logger and the panic hook once; later calls are no-ops.
pub fn init() {
    static LOGGER: StderrLogger = StderrLogger;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level_from(std::env::var("KIZUNA_LOG").ok().as_deref()));
        std::panic::set_hook(Box::new(log_panic));
    }
}

/// The panic hook: one error line through the logger.
fn log_panic(info: &PanicHookInfo<'_>) {
    let at = info.location().map(|l| (l.file(), l.line()));
    log::error!("{}", panic_line(info.payload(), at));
}

/// What the log says about a panic: where, and its message only when it is a literal.
fn panic_line(payload: &(dyn Any + Send), at: Option<(&str, u32)>) -> String {
    let what = payload
        .downcast_ref::<&'static str>()
        .map_or_else(String::new, |message| format!(": {message}"));
    match at {
        Some((file, line)) => format!("panicked at {file}:{line}{what}"),
        None => format!("panicked{what}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_one_line_with_a_literal_message_only() {
        let literal: Box<dyn Any + Send> = Box::new("the list lost its anchor");
        assert_eq!(
            panic_line(literal.as_ref(), Some(("src/list.rs", 12))),
            "panicked at src/list.rs:12: the list lost its anchor"
        );
        let formatted: Box<dyn Any + Send> = Box::new(String::from("token kzs_secret"));
        assert_eq!(panic_line(formatted.as_ref(), None), "panicked");
    }

    #[test]
    fn level_defaults_to_warn_and_reads_names() {
        assert_eq!(level_from(None), LevelFilter::Warn);
        assert_eq!(level_from(Some("nonsense")), LevelFilter::Warn);
        assert_eq!(level_from(Some("DEBUG")), LevelFilter::Debug);
        assert_eq!(level_from(Some(" error ")), LevelFilter::Error);
    }
}
