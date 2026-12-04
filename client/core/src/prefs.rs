//! Small per-user state kept between runs (pane sizes, later window frames
//! and drafts' metadata): one JSON file per name in the app's state folder.
//!
//! Never secrets: those go to the OS keychain. A file that is missing, from
//! an older build or damaged reads as "nothing saved", so the app starts
//! with defaults instead of failing.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Where state is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    dir: PathBuf,
}

impl Prefs {
    /// State in `dir` (tests use a temporary folder).
    #[must_use]
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The app's state folder: `KIZUNA_STATE_DIR` if set, else the platform's
    /// usual place (`~/Library/Application Support/Kizuna` on macOS,
    /// `$XDG_STATE_HOME/kizuna` or `~/.local/state/kizuna` on Linux,
    /// `%APPDATA%\Kizuna` on Windows). `None` without a home folder.
    #[must_use]
    pub fn app() -> Option<Self> {
        if let Some(dir) = std::env::var_os("KIZUNA_STATE_DIR").filter(|d| !d.is_empty()) {
            return Some(Self::at(dir));
        }
        app_dir().map(Self::at)
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }

    /// What was saved under `name`, or `None` if nothing usable was.
    #[must_use]
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = std::fs::read_to_string(self.path(name)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Saves `value` under `name`. Written to a temporary file and renamed,
    /// so a crash mid-write never leaves half a file.
    ///
    /// # Errors
    /// If the folder can't be created or the file written.
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
        let path = self.path(name);
        let partial = path.with_extension("json.partial");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &path)
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// Per app: "Kizuna Dev" keeps its own settings beside "Kizuna".
fn app_dir() -> Option<PathBuf> {
    let name = kizuna_build_info::app_name();
    if cfg!(target_os = "macos") {
        Some(home()?.join("Library/Application Support").join(name))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join(name))
    } else {
        let state = std::env::var_os("XDG_STATE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(home()?.join(".local/state")))?;
        Some(state.join(name.to_lowercase().replace(' ', "-")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Sizes {
        sidebar: f32,
        open: bool,
    }

    fn temp() -> Prefs {
        let dir = std::env::temp_dir().join(format!(
            "kizuna-prefs-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Prefs::at(dir)
    }

    #[test]
    fn saves_and_loads_by_name() {
        let prefs = temp();
        assert_eq!(prefs.load::<Sizes>("shell"), None, "nothing saved yet");
        let sizes = Sizes {
            sidebar: 300.0,
            open: true,
        };
        prefs.save("shell", &sizes).expect("saved");
        assert_eq!(prefs.load::<Sizes>("shell"), Some(sizes));
        assert!(!prefs.dir().join("shell.json.partial").exists());
        let _ = std::fs::remove_dir_all(prefs.dir());
    }

    #[test]
    fn damaged_or_old_files_read_as_nothing_saved() {
        let prefs = temp();
        std::fs::create_dir_all(prefs.dir()).expect("dir");
        std::fs::write(prefs.dir().join("shell.json"), "{ not json").expect("write");
        assert_eq!(prefs.load::<Sizes>("shell"), None);
        std::fs::write(prefs.dir().join("shell.json"), r#"{"width": 3}"#).expect("write");
        assert_eq!(prefs.load::<Sizes>("shell"), None);
        let _ = std::fs::remove_dir_all(prefs.dir());
    }
}
