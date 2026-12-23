//! The files this app makes to send: a picture pasted from the clipboard (it has no file of its
//! own), and the small previews uploaded beside pictures. They go in one folder of the app's
//! cache (`previews`), the person's alone, and aren't encrypted, since the upload streams them
//! from disk; what bounds that is how short they stay:
//!
//! - **Gone when done with:** sent with a message, or its tile removed (the engine says so,
//!   `Effect::DiscardFile`); or never handed over (a [`MadeFile`] dropped).
//! - **Gone with the person:** the folder is emptied at every kind of sign-out, as the app
//!   quits without their session kept, and at a launch with nobody signed in, as Quick Look's
//!   cache is ([`super::super::file_previews::Cache`]); what is being made as it empties never
//!   lands after ([`Making`]). Quitting with the session kept takes this run's: a tray doesn't
//!   outlive the app.
//! - **Swept:** those older than a day that no one here waits for (a run that crashed left
//!   them), at launch and as new ones are made. One still in a tray is never swept, however long
//!   it waits.
//!
//! Only files made here are ever removed: a file the person attached is never touched.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use gpui::Context;

use crate::file_previews::remove_all;
use crate::{Session, log_warn};

/// How long one that nobody here waits for may stay.
const KEEP_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// What a file is made for: its name begins with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MadeFor {
    /// A picture's preview.
    Preview,
    /// A picture pasted.
    Pasted,
}

impl MadeFor {
    const fn prefix(self) -> &'static str {
        match self {
            Self::Preview => "preview-",
            Self::Pasted => "pasted-",
        }
    }
}

/// The folder of the files this app makes to send.
#[derive(Debug, Clone)]
pub struct MadeFiles {
    root: PathBuf,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    /// How many times it was emptied.
    cleared: u64,
    /// This run's, not done with.
    waiting: BTreeSet<PathBuf>,
}

/// The right to make files now; after the folder is emptied it makes none.
#[derive(Debug, Clone)]
pub struct Making {
    files: MadeFiles,
    cleared: u64,
}

/// A file made, whole. Dropped before it is handed to an upload, it is deleted.
#[derive(Debug)]
pub struct MadeFile {
    files: MadeFiles,
    path: PathBuf,
    handed: bool,
}

impl MadeFiles {
    /// The files made in `root` (made when first written).
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What makes files for the person signed in now.
    #[must_use]
    pub fn making(&self) -> Making {
        Making {
            files: self.clone(),
            cleared: self.state().cleared,
        }
    }

    /// The upload of the file at `path` is over: it goes, if it was made here.
    fn done_with(&self, path: &Path) {
        if self.state().waiting.remove(path) {
            remove(path);
        }
    }

    /// The whole folder goes, now.
    pub(crate) fn clear(&self) {
        let mut state = self.state();
        state.cleared += 1;
        state.waiting.clear();
        let left = remove_all(&self.root);
        if let Some(e) = left.first() {
            let n = left.len();
            log_warn(&format!("clearing the files made to send: {n} left: {e}"));
        }
    }

    /// This run's go, now (another copy of the app may have some of its own).
    fn clear_this_runs(&self) {
        let mut state = self.state();
        state.cleared += 1;
        for path in std::mem::take(&mut state.waiting) {
            remove(&path);
        }
    }

    /// Those older than [`KEEP_FOR`] at `now` that no one here waits for go.
    fn sweep(&self, now: SystemTime) {
        let folder = std::fs::symlink_metadata(&self.root);
        if !folder.is_ok_and(|meta| meta.is_dir()) {
            return; // None yet, or a link: what it leads to isn't the app's.
        }
        let state = self.state();
        for entry in std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let made = entry.metadata().and_then(|m| m.modified());
            let age = made.ok().and_then(|at| now.duration_since(at).ok());
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let ours = [MadeFor::Preview, MadeFor::Pasted].map(MadeFor::prefix);
            if age.is_some_and(|age| age > KEEP_FOR)
                && ours.iter().any(|prefix| name.starts_with(prefix))
                && !state.waiting.contains(&entry.path())
            {
                remove(&entry.path());
            }
        }
    }
}

impl Making {
    /// `bytes` in a new file ending in `extension`, whole. Blocking.
    ///
    /// # Errors
    /// The folder isn't the app's own, the file can't be written, or the folder was emptied
    /// meanwhile; the text is for the log.
    pub fn write(&self, of: MadeFor, extension: &str, bytes: &[u8]) -> Result<MadeFile, String> {
        self.files.sweep(SystemTime::now());
        let path = self.files.root.join(unique(of, extension));
        // Begun under the lock and written outside it: a big one never holds up the app.
        let mut file = {
            let mut state = self.files.state();
            if state.cleared != self.cleared {
                return Err("the folder was emptied".to_owned());
            }
            private_folder(&self.files.root)?;
            let file = new_file(&path).map_err(|e| e.to_string())?;
            state.waiting.insert(path.clone());
            file
        };
        let made = MadeFile {
            files: self.files.clone(),
            path,
            handed: false,
        };
        let written = file.write_all(bytes);
        drop(file);
        written.map_err(|e| e.to_string())?;
        if self.files.state().cleared != self.cleared {
            // Emptied as it was written: where an open file can't be removed, it is still there.
            remove(&made.path);
            return Err("the folder was emptied".to_owned());
        }
        Ok(made)
    }
}

impl MadeFile {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// An upload has it now (`AttachFile` took it): it stays until the engine is done with it.
    pub fn hand_over(mut self) {
        self.handed = true;
    }
}

impl Drop for MadeFile {
    fn drop(&mut self) {
        if !self.handed {
            self.files.done_with(&self.path);
        }
    }
}

impl Session {
    /// Makes the files to send in `files` (the app, once at launch). With nobody signed in
    /// whatever is there goes now; else what a crash left is swept, off the UI thread.
    pub fn set_made_files(&mut self, files: MadeFiles, cx: &mut Context<Self>) {
        if self.engine.account().is_none() {
            files.clear();
        } else {
            let swept = files.clone();
            cx.background_executor()
                .spawn(async move { swept.sweep(SystemTime::now()) })
                .detach();
        }
        self.transfers.made = Some(files);
    }

    /// Where files to send are made, if anywhere.
    #[must_use]
    pub fn made_files(&self) -> Option<&MadeFiles> {
        self.transfers.made.as_ref()
    }

    /// The engine is done with the file at `source`.
    pub(crate) fn discard_file(&self, source: &str) {
        if let Some(files) = &self.transfers.made {
            files.done_with(Path::new(source));
        }
    }

    /// The person's session ended: nothing made for them stays.
    pub(crate) fn forget_made_files(&self) {
        if let Some(files) = &self.transfers.made {
            files.clear();
        }
    }

    /// The app quits with their session kept: this run's go.
    pub(crate) fn made_files_at_quit(&self) {
        if let Some(files) = &self.transfers.made {
            files.clear_this_runs();
        }
    }
}

/// Removes the file at `path`; gone already is fine.
fn remove(path: &Path) {
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log_warn(&format!("removing a file made to send: {e}"));
    }
}

/// Makes `folder` if missing, the person's alone (`0700` where folders have modes), and
/// refuses one that is a link or isn't a folder: nothing goes where someone else could swap it.
fn private_folder(folder: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder).map_err(|e| e.to_string())?;
    let meta = std::fs::symlink_metadata(folder).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("the folder isn't one of its own".to_owned());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        if meta.mode() & 0o077 != 0 {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// A new file at `path`, never an existing one (nor through a link), the person's alone.
fn new_file(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// A new file's name: unique for the run and the moment.
fn unique(of: MadeFor, extension: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let at = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{}{at}-{n}.{extension}", of.prefix())
}

#[cfg(test)]
#[path = "made_files_tests.rs"]
mod tests;
