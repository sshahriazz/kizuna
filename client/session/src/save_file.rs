//! Putting a downloaded file into a folder (C24): its name made safe, written to a temporary
//! file of its own, marked as from the internet, then placed under a name nobody has, never
//! over another file.
//!
//! - **The name** ([`safe_name`]): the message's, its last part only, without the
//!   characters that reorder or hide text (`names::plain`), without characters file
//!   systems refuse, not hidden, not ending in dots or spaces, not one of Windows' device
//!   names ("CON", "LPT1"), and at most [`NAME_BYTES_MAX`] bytes (its extension kept).
//! - **Its own temporary file** ([`temp_in`]): `.kizuna-<file>-<random>.part` beside where
//!   it goes, made new (never an existing one): two downloads of one name at once, or one
//!   begun again after a stop, never write into each other's. Only that file is removed
//!   when a download doesn't finish.
//! - **Marked as downloaded** ([`quarantine`]): on macOS the `com.apple.quarantine`
//!   attribute names the app (Gatekeeper asks before anything in it runs); on Windows the
//!   `Zone.Identifier` stream says it came from the internet (zone 3).
//! - **Placed without overwriting** ([`place`]): a hard link under the first free name
//!   ("report.pdf", "report (2).pdf", …), which fails rather than replace a file someone
//!   made meanwhile; on disks without hard links, a rename where nothing is.
//! - **Swept** ([`sweep`]): temporary files of ours over an hour untouched (a crash's) are
//!   removed once a run, before the first download.

use std::collections::hash_map::RandomState;
use std::fs::{File, OpenOptions};
use std::hash::{BuildHasher as _, Hasher as _};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use kizuna_client_core::backend::AttachmentId;
use kizuna_client_view::channel::attachments::names;

/// The name a file without a usable one is saved under.
pub(crate) const NAMELESS: &str = "Download";
/// The longest name saved, in bytes (file systems allow 255; " (999)" and the temporary
/// file's wrapping fit beside it).
pub(crate) const NAME_BYTES_MAX: usize = 200;
/// The longest extension kept when a name is cut.
const EXT_BYTES_MAX: usize = 16;
/// Temporary files of ours: `.kizuna-<file>-<random>.part`.
const TEMP_PREFIX: &str = ".kizuna-";
const TEMP_SUFFIX: &str = ".part";
/// Untouched this long, a temporary file of ours is a crash's.
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);
/// Names tried before giving up ("report (999).pdf").
const NAMES_TRIED: u32 = 999;
/// Windows' device names: a file can't be called these, whatever its extension.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// `filename` as a file name of its own (see the module's notes); [`NAMELESS`] if nothing is
/// left.
pub(crate) fn safe_name(filename: &str) -> String {
    let plain = names::plain(filename);
    let last = plain.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .map(|c| match c {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .trim();
    if trimmed.is_empty() {
        return NAMELESS.to_owned();
    }
    let capped = cap(trimmed);
    let stem = capped.split('.').next().unwrap_or_default().trim_end();
    if RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        format!("_{capped}")
    } else {
        capped
    }
}

/// `name` within [`NAME_BYTES_MAX`] bytes, cut at a character, its extension kept.
fn cap(name: &str) -> String {
    if name.len() <= NAME_BYTES_MAX {
        return name.to_owned();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= EXT_BYTES_MAX => (stem, Some(ext)),
        _ => (name, None),
    };
    let mut end = NAME_BYTES_MAX
        .saturating_sub(ext.map_or(0, |e| e.len() + 1))
        .min(stem.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let stem = stem[..end].trim_end_matches(['.', ' ']);
    match ext {
        Some(ext) => format!("{stem}.{ext}"),
        None => stem.to_owned(),
    }
}

/// `name` numbered `n` (1: as it is): "report (2).pdf".
fn numbered(name: &str, n: u32) -> String {
    if n <= 1 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

/// A temporary file of ours, new.
pub(crate) struct Temp {
    pub path: PathBuf,
    pub file: File,
}

/// A number nobody guesses: the process's random hash keys, the time and a count.
fn nonce() -> u64 {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut h = RandomState::new().build_hasher();
    h.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    let at = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    h.write_u128(at);
    h.write_u32(std::process::id());
    h.finish()
}

/// A new temporary file in `folder` for downloading `file`.
///
/// # Errors
/// The folder can't be written.
pub(crate) fn temp_in(folder: &Path, file: AttachmentId) -> io::Result<Temp> {
    let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
    for _ in 0..8 {
        let name = format!("{TEMP_PREFIX}{file}-{:016x}{TEMP_SUFFIX}", nonce());
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok(Temp { path, file }),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Places the whole file at `temp` in `folder` as `name`, or the first free numbered name,
/// never over a file; `temp` is gone after. Where it went.
///
/// # Errors
/// It couldn't be placed (`temp` is left for the caller to remove).
pub(crate) fn place(temp: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    for n in 1..=NAMES_TRIED {
        let into = folder.join(numbered(name, n));
        match std::fs::hard_link(temp, &into) {
            Ok(()) => {
                let _ = std::fs::remove_file(temp);
                return Ok(into);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) if into.symlink_metadata().is_ok() => {}
            // No hard links on this disk: a rename where nothing is.
            Err(_) => {
                std::fs::rename(temp, &into)?;
                return Ok(into);
            }
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// Marks the file at `path` as downloaded from the internet (see the module's notes); other
/// systems have no such mark.
///
/// # Errors
/// The mark couldn't be set (the download still lands).
pub(crate) fn quarantine(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let app = kizuna_build_info::app_name().replace(';', " ");
        let value = format!("0081;{secs:08x};{app};");
        let status = std::process::Command::new("/usr/bin/xattr")
            .args(["-w", "com.apple.quarantine", &value])
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        if !status.success() {
            return Err(io::Error::other("xattr refused"));
        }
    }
    #[cfg(windows)]
    {
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        std::fs::write(PathBuf::from(stream), "[ZoneTransfer]\r\nZoneId=3\r\n")?;
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = path;
    Ok(())
}

/// Once a run: removes temporary files of ours in `folder` untouched for [`STALE_AFTER`].
pub(crate) fn sweep_once(folder: &Path) {
    static SWEPT: Once = Once::new();
    SWEPT.call_once(|| sweep(folder, STALE_AFTER));
}

/// Removes the temporary files of ours in `folder` untouched for `stale` (files only, never
/// what a link points to).
pub(crate) fn sweep(folder: &Path, stale: Duration) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ours = name.starts_with(TEMP_PREFIX) && name.ends_with(TEMP_SUFFIX);
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age >= stale);
        if ours && is_file && old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
#[path = "save_file_tests.rs"]
pub(crate) mod tests;
