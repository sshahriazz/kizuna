//! The files kept for the system's preview (Quick Look): a folder of the app's cache, one
//! folder per file id, holding the file under its safe name (the previewer reads the kind from
//! the extension and shows the name as its title).
//!
//! - **Keyed by file id** ([`Cache::path`]): `<root>/<file id>/<safe name>`. A file is a hit
//!   ([`Cache::hit`]) only if it is there, whole (the size its message said): a hit is reused
//!   and never fetched again, and its time is touched, so it is the last to go.
//! - **Written whole or not at all** ([`Hold::temp`], [`Hold::place`]): into a temporary file
//!   of its own beside where it goes, marked as from the internet (`com.apple.quarantine`, as
//!   Downloads are: the previewer never runs it, and opening it from the cache asks first),
//!   then renamed into place.
//! - **Bounded** ([`Cache::trim`], [`Budget`]): files untouched past the budget's age go, then
//!   the least recently used until the whole fits its bytes; never one held as it trims
//!   ([`Hold`]: on its way, or last shown). Trimmed at launch and after each file lands.
//! - **The person's alone**: cleared when their session ends ([`Cache::clear`]).
//! - **One change at a time**: making a file, putting it in place, trimming and clearing share
//!   a lock, and a [`Hold`] from before a clear writes nothing after it. So nothing of the
//!   person before lands once their files are gone, and nothing of the next one's is cleared.
//! - **Not encrypted**: the previewer opens the file itself. What bounds that is the budget
//!   and the clearing.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use kizuna_client_core::backend::AttachmentId;

use crate::save_file::{self, Temp, safe_name};

/// How much the cache may keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// The bytes of every file kept, together.
    pub bytes: u64,
    /// The longest a file is kept untouched.
    pub age: Duration,
}

impl Budget {
    /// The app's: 1 GiB, a week.
    pub const APP: Self = Self {
        bytes: 1 << 30,
        age: Duration::from_secs(7 * 24 * 60 * 60),
    };
}

/// The cache at its root folder (its clones are the same cache).
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
    budget: Budget,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// How many times it was cleared.
    cleared: u64,
    /// The files held, how many times each.
    held: BTreeMap<AttachmentId, u32>,
}

/// One file in use: on its way, or shown. Never trimmed while held; the only way to write it.
#[derive(Debug)]
pub(crate) struct Hold {
    cache: Cache,
    file: AttachmentId,
    /// The clears before it: after another, it writes nothing.
    cleared: u64,
}

/// One file's folder, as trimming sees it.
struct Kept {
    dir: PathBuf,
    bytes: u64,
    used: SystemTime,
}

impl Cache {
    /// The cache in `root` (made when first written), within `budget`.
    #[must_use]
    pub fn new(root: PathBuf, budget: Budget) -> Self {
        Self {
            root,
            budget,
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Holds `file` until dropped.
    pub(crate) fn hold(&self, file: AttachmentId) -> Hold {
        let mut state = self.state();
        *state.held.entry(file).or_default() += 1;
        Hold {
            cache: self.clone(),
            file,
            cleared: state.cleared,
        }
    }

    /// Its budget.
    #[must_use]
    pub const fn budget(&self) -> Budget {
        self.budget
    }

    /// `file`'s folder.
    fn dir(&self, file: AttachmentId) -> PathBuf {
        self.root.join(file.to_string())
    }

    /// Where `file`, named `filename` in its message, is kept.
    #[must_use]
    pub fn path(&self, file: AttachmentId, filename: &str) -> PathBuf {
        self.dir(file).join(safe_name(filename))
    }

    /// `file`'s copy, if it is here whole (`size_bytes` long): touched, so it goes last.
    #[must_use]
    pub fn hit(&self, file: AttachmentId, filename: &str, size_bytes: u64) -> Option<PathBuf> {
        let path = self.path(file, filename);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() != size_bytes {
            return None;
        }
        touch(&path);
        Some(path)
    }

    /// Keeps the cache within its budget at `now`: what is past its age goes, then the least
    /// recently used until the rest fits; never a file held now, nor a folder with nothing in
    /// it yet.
    pub(crate) fn trim(&self, now: SystemTime) {
        let state = self.state();
        let held: Vec<String> = state.held.keys().map(ToString::to_string).collect();
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        let mut in_use = 0;
        let mut kept = Vec::new();
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Some(k) = measure(entry.path()) else {
                continue;
            };
            if held.contains(&entry.file_name().to_string_lossy().into_owned()) {
                in_use += k.bytes;
            } else {
                kept.push(k);
            }
        }
        kept.retain(|k| {
            let old = now
                .duration_since(k.used)
                .is_ok_and(|age| age > self.budget.age);
            if old {
                let _ = std::fs::remove_dir_all(&k.dir);
            }
            !old
        });
        let mut total = kept.iter().map(|k| k.bytes).sum::<u64>() + in_use;
        kept.sort_by_key(|k| k.used);
        for k in kept {
            if total <= self.budget.bytes {
                break;
            }
            if std::fs::remove_dir_all(&k.dir).is_ok() {
                total = total.saturating_sub(k.bytes);
            }
        }
        drop(state);
    }

    /// Everything in it goes, now (the person's session ended): a file on its way, held before
    /// this, is never put in place after. What can't be removed is passed over, and the rest
    /// goes all the same.
    pub(crate) fn clear(&self) {
        let mut state = self.state();
        state.cleared += 1;
        let left = remove_all(&self.root);
        if let Some(e) = left.first() {
            let n = left.len();
            crate::log_warn(&format!("clearing the preview cache: {n} left behind: {e}"));
        }
        drop(state);
    }
}

impl Hold {
    pub(crate) const fn cache(&self) -> &Cache {
        &self.cache
    }

    /// The cache's lock, unless it was cleared since the file was held.
    fn state(&self) -> io::Result<MutexGuard<'_, State>> {
        let state = self.cache.state();
        if state.cleared == self.cleared {
            Ok(state)
        } else {
            Err(io::Error::other("the cache was cleared"))
        }
    }

    /// A new temporary file in the file's folder.
    ///
    /// # Errors
    /// The folder can't be made or written, or the cache was cleared.
    pub(crate) fn temp(&self) -> io::Result<Temp> {
        let _state = self.state()?;
        let dir = self.cache.dir(self.file);
        std::fs::create_dir_all(&dir)?;
        save_file::temp_in(&dir, self.file)
    }

    /// The whole file at `temp` marked as from the internet and put in place as `filename`
    /// (over an older copy of its own). Where it is.
    ///
    /// # Errors
    /// It couldn't be renamed (`temp` is left to [`Hold::discard`]), or the cache was cleared.
    pub(crate) fn place(&self, temp: &Path, filename: &str) -> io::Result<PathBuf> {
        if let Err(e) = save_file::quarantine(temp) {
            crate::log_warn(&format!("marking a preview as from the internet: {e}"));
        }
        self.settle(temp, filename)
    }

    /// `temp` renamed into place, unless the cache was cleared.
    fn settle(&self, temp: &Path, filename: &str) -> io::Result<PathBuf> {
        let _state = self.state()?;
        let into = self.cache.path(self.file, filename);
        std::fs::rename(temp, &into)?;
        Ok(into)
    }

    /// Removes `temp`, and the file's folder if nothing is left in it.
    pub(crate) fn discard(&self, temp: &Path) {
        let _state = self.cache.state();
        let _ = std::fs::remove_file(temp);
        // Only an empty folder goes this way.
        let _ = std::fs::remove_dir(self.cache.dir(self.file));
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut state = self.cache.state();
        if let Some(n) = state.held.get_mut(&self.file) {
            *n -= 1;
            if *n == 0 {
                state.held.remove(&self.file);
            }
        }
    }
}

/// Removes `path` and everything in it (never through a link), going on past what can't be
/// removed: why each of those couldn't.
pub(crate) fn remove_all(path: &Path) -> Vec<io::Error> {
    let is_dir = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    if !is_dir {
        return failed(std::fs::remove_file(path)).into_iter().collect();
    }
    let mut left: Vec<io::Error> = match std::fs::read_dir(path) {
        Ok(entries) => entries
            .flatten()
            .flat_map(|e| remove_all(&e.path()))
            .collect(),
        Err(e) => vec![e],
    };
    // Something left in it: that was said already.
    if left.is_empty() {
        left.extend(failed(std::fs::remove_dir(path)));
    }
    left
}

/// Why something couldn't be removed; gone already is fine.
fn failed(removed: io::Result<()>) -> Option<io::Error> {
    removed
        .err()
        .filter(|e| e.kind() != io::ErrorKind::NotFound)
}

/// `dir`'s bytes and when it was last used (its newest file's time); none if it is empty.
fn measure(dir: PathBuf) -> Option<Kept> {
    let mut bytes = 0;
    let mut used = None;
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        bytes += meta.len();
        if let Ok(at) = meta.modified() {
            used = used.max(Some(at));
        }
    }
    used.map(|used| Kept { dir, bytes, used })
}

/// Sets `path`'s time to now (best effort).
fn touch(path: &Path) {
    if let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
