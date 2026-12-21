//! Desktop logging (ported from v1): prints what GPUI, the kit and the app report through the
//! `log` facade to stderr, so platform problems are visible instead of silent, and appends the
//! same lines to `kizuna.log` in the app's state folder ([`Prefs::app`]), where a release
//! build's problems can be found: a Windows release has no console, so its stderr goes
//! nowhere. At launch a log over [`KEEP_BYTES`] moves to `kizuna.log.old` (one kept), so it
//! never grows without end. Never a secret: nothing here logs the session token, and sign-in
//! failures log their reason, not the link.
//!
//! Level: `KIZUNA_LOG` = `error` | `warn` (default) | `info` | `debug` | `trace`.
//!
//! A panic anywhere is logged the same way, at error level, by the app's panic hook (O6), not
//! printed by Rust's default hook: where it happened, and its message only when that is a
//! literal in the code (a formatted one could carry what it formatted: a token, an address).

use std::any::Any;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use kizuna_client_host_native::prefs::Prefs;
use log::{LevelFilter, Log, Metadata, Record};

/// The log file's name in the state folder.
const FILE: &str = "kizuna.log";
/// The one older log kept beside it.
const OLD: &str = "kizuna.log.old";
/// How big the log may be at launch before it moves aside.
pub const KEEP_BYTES: u64 = 1024 * 1024;

struct Logger {
    /// The log file, once [`init`] opened it (none without a state folder, or if it can't be
    /// opened: stderr still has the lines).
    file: OnceLock<Mutex<File>>,
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let line = line(record);
            eprintln!("{line}");
            if let Some(file) = self.file.get() {
                let mut file = file
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let _ = writeln!(file, "{line}");
            }
        }
    }

    fn flush(&self) {
        if let Some(file) = self.file.get() {
            let _ = file
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .flush();
        }
    }
}

/// One log line.
fn line(record: &Record) -> String {
    format!(
        "kizuna-desktop {:5} {}: {}",
        record.level(),
        record.target(),
        record.args()
    )
}

/// Opens (appending) the log in `dir`, making the folder if needed; moves a log over
/// [`KEEP_BYTES`] to [`OLD`] first. On Unix only its owner may read it (0600). Returns the
/// file and its path.
fn open_log(dir: &Path) -> Option<(File, PathBuf)> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > KEEP_BYTES) {
        let _ = std::fs::rename(&path, dir.join(OLD));
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&path).ok()?;
    // Only the person reads it (a log made before this rule too).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    Some((file, path))
}

/// The level named by `KIZUNA_LOG` (case-insensitive), `warn` if unset or unknown.
#[must_use]
pub fn level_from(value: Option<&str>) -> LevelFilter {
    value
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(LevelFilter::Warn)
}

/// Installs the logger (stderr and the state folder's log file) and the panic hook once;
/// later calls are no-ops.
pub fn init() {
    static LOGGER: Logger = Logger {
        file: OnceLock::new(),
    };
    if log::set_logger(&LOGGER).is_ok() {
        if let Some((file, _)) = Prefs::app().and_then(|prefs| open_log(prefs.dir())) {
            let _ = LOGGER.file.set(Mutex::new(file));
        }
        log::set_max_level(level_from(std::env::var("KIZUNA_LOG").ok().as_deref()));
        std::panic::set_hook(Box::new(log_panic));
    }
}

/// The panic hook: one error line through the logger, written out at once (the process may
/// be about to end).
fn log_panic(info: &PanicHookInfo<'_>) {
    let at = info.location().map(|l| (l.file(), l.line()));
    log::error!("{}", panic_line(info.payload(), at));
    log::logger().flush();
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

    /// A fresh folder for one test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kizuna-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn lines_reach_the_state_folders_log_file() {
        let dir = folder("lines");
        let (file, path) = open_log(&dir.join("state")).expect("opened, its folder made");
        let logger = Logger {
            file: OnceLock::from(Mutex::new(file)),
        };
        log::set_max_level(LevelFilter::Warn);
        logger.log(
            &Record::builder()
                .level(log::Level::Error)
                .target("kizuna")
                .args(format_args!("panicked at src/list.rs:12"))
                .build(),
        );
        logger.flush();
        let written = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            written,
            "kizuna-desktop ERROR kizuna: panicked at src/list.rs:12\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "only the person reads it");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_log_grown_too_big_moves_aside_at_launch() {
        let dir = folder("aside");
        std::fs::create_dir_all(&dir).unwrap();
        let big = vec![b'x'; usize::try_from(KEEP_BYTES).unwrap() + 1];
        std::fs::write(dir.join(FILE), &big).unwrap();
        let (_, path) = open_log(&dir).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0, "a new log");
        assert_eq!(
            std::fs::metadata(dir.join(OLD)).unwrap().len(),
            KEEP_BYTES + 1,
            "the old one kept"
        );
        std::fs::write(&path, b"small").unwrap();
        let _ = open_log(&dir).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"small",
            "a small one goes on"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn level_defaults_to_warn_and_reads_names() {
        assert_eq!(level_from(None), LevelFilter::Warn);
        assert_eq!(level_from(Some("nonsense")), LevelFilter::Warn);
        assert_eq!(level_from(Some("DEBUG")), LevelFilter::Debug);
        assert_eq!(level_from(Some(" error ")), LevelFilter::Error);
    }
}
