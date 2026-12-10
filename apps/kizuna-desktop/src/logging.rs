//! Desktop logging (ported from v1): prints what GPUI, the kit and the app report through the
//! `log` facade to stderr, so platform problems are visible instead of silent. Never a secret:
//! nothing here logs the session token, and sign-in failures log their reason, not the link.
//!
//! Level: `KIZUNA_LOG` = `error` | `warn` (default) | `info` | `debug` | `trace`.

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

/// Installs the stderr logger once; later calls are no-ops.
pub fn init() {
    static LOGGER: StderrLogger = StderrLogger;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level_from(std::env::var("KIZUNA_LOG").ok().as_deref()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_defaults_to_warn_and_reads_names() {
        assert_eq!(level_from(None), LevelFilter::Warn);
        assert_eq!(level_from(Some("nonsense")), LevelFilter::Warn);
        assert_eq!(level_from(Some("DEBUG")), LevelFilter::Debug);
        assert_eq!(level_from(Some(" error ")), LevelFilter::Error);
    }
}
