//! The folders the app writes files into on this device.

use std::path::PathBuf;

/// The person's home folder, if known.
fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The person's Downloads folder, else their home folder (the file's
/// row says which: "Saved to …"); empty when neither is known (nothing is
/// saved then).
pub(crate) fn downloads_folder() -> PathBuf {
    let Some(home) = home() else {
        return PathBuf::new();
    };
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

/// The app's own cache folder, the person's alone (never a shared temporary folder):
/// `~/Library/Caches/<app>` on macOS, `%LOCALAPPDATA%\<app>` on Windows,
/// `$XDG_CACHE_HOME/<app>` (or `~/.cache`) elsewhere. `None` when no such folder is known.
fn cache_folder() -> Option<PathBuf> {
    let name = kizuna_build_info::app_name();
    if cfg!(target_os = "macos") {
        Some(home()?.join("Library/Caches").join(name))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join(name))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(home()?.join(".cache")))
            .map(|d| d.join(name.to_lowercase().replace(' ', "-")))
    }
}

/// Where the files the app makes to send go (previews, pictures pasted:
/// [`MadeFiles`](crate::MadeFiles)): `previews` in the app's cache folder. `None` when no such
/// folder is known.
#[must_use]
pub fn previews_folder() -> Option<PathBuf> {
    Some(cache_folder()?.join("previews"))
}

/// Where files are kept for the system's preview (Quick Look): `files` in the app's cache
/// folder, beside `previews`. `None` when no such folder is known.
#[must_use]
pub fn preview_files_folder() -> Option<PathBuf> {
    Some(cache_folder()?.join("files"))
}
