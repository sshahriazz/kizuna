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

/// Where the previews of pictures being sent are made: the app's own
/// cache folder, the person's alone (never a shared temporary folder):
/// `~/Library/Caches/<app>/previews` on macOS, `%LOCALAPPDATA%\<app>\previews`
/// on Windows, `$XDG_CACHE_HOME/<app>/previews` (or `~/.cache`) elsewhere.
/// `None` when no such folder is known.
#[must_use]
pub fn previews_folder() -> Option<PathBuf> {
    let name = kizuna_build_info::app_name();
    let cache = if cfg!(target_os = "macos") {
        home()?.join("Library/Caches").join(name)
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)?
            .join(name)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(home()?.join(".cache")))?
            .join(name.to_lowercase().replace(' ', "-"))
    };
    Some(cache.join("previews"))
}
