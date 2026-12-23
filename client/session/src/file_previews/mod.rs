//! A message's files shown by the system's previewer (Quick Look on macOS, through GPUI's
//! `Window::preview_file`; owner 2026-12-23), one file at a time. The kit draws the Preview and
//! opens the file ([`PreviewTarget`]); this brings the file to this device. The app says where
//! to keep it ([`Session::set_preview_cache`]).
//!
//! - **Here first.** A file saved to Downloads is shown from there; else it comes into the
//!   app's cache folder ([`Cache`]), keyed by its id, and is shown from there next time with no
//!   request at all.
//! - **Never fetched twice.** A Download of the file on its way is waited for, and a Download
//!   asked for after (or while) a preview brings it takes the cache's copy ([`Kept`]).
//! - **One wanted at a time** ([`Wanted`]): asking for another file replaces the one before,
//!   whose fetch stops and which never opens. Asking again for the one on its way stops it,
//!   as leaving its channel or thread does ([`Session::previews_left`]) and closing its window.
//!   Its card scrolled out of view doesn't: it goes on, and shows so when it is back. At most
//!   [`FETCHES_MOST`] run at once (one stopped may still be winding down, one may go on for a
//!   Download).
//! - **It opens only where the person still is**: focus on that card's Preview, in the window
//!   in front. Moved on, they hear that it is ready; it is kept, and opens at once when asked
//!   for again. A key held there (GPUI drops a preview then): it opens as the key is let go.
//! - **How it stands** (coming, failed) is the store's (`FileSaves::preview`), told under the
//!   topic Downloads tell theirs: the channel redraws the one row.
//! - **The person's alone, and not encrypted** (the previewer reads the file itself): kept
//!   within [`Budget::APP`], and gone when their session ends, when the app quits without one
//!   kept, and at a launch with nobody signed in ([`Session::forget_previews`]).

mod cache;
mod fetch;
mod kept;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, SystemTime};

use gpui::{App, Context, EntityId};
use kizuna_client_core::backend::AttachmentId;
use kizuna_client_engine::{Intent, MediaIntent};
use kizuna_client_store::{FileSave, PreviewStep, SaveFailure, SaveState};
use kizuna_client_view::channel::attachments::words;
use kizuna_ui_kit::media::{PreviewOpened, PreviewTarget};

pub(crate) use cache::remove_all;
pub use cache::{Budget, Cache};
pub(crate) use kept::Kept;

use crate::{FileReader, Session, log_warn};
use cache::Hold;
use fetch::Progress;

/// How often a running fetch is looked in on.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The most fetches running at once.
const FETCHES_MOST: usize = 2;

/// A file to preview: one of a message's attachments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFile {
    pub file: AttachmentId,
    /// What it is called where it is shown.
    pub name: String,
    /// Its name in the message.
    pub filename: String,
    pub size_bytes: u64,
    /// The screen it is shown on: left, its fetch stops ([`Session::previews_left`]).
    pub screen: EntityId,
}

/// The file the person waits to see.
struct Wanted {
    file: PreviewFile,
    target: PreviewTarget,
    /// Its Download is on its way: waited for, not fetched.
    on_save: bool,
    /// Its Download ended with no file: fetched after all.
    after_save: bool,
}

/// How a test reads a file.
#[cfg(test)]
type ReaderFor = std::rc::Rc<dyn Fn(&PreviewFile) -> Option<FileReader>>;

/// The previews' state in the session.
#[derive(Default)]
pub(crate) struct Previews {
    cache: Option<Cache>,
    wanted: Option<Wanted>,
    /// Moves on with each thing asked: what was asked before it never opens.
    turn: u64,
    running: BTreeMap<AttachmentId, Arc<Progress>>,
    /// The fetches' threads still alive.
    threads: Arc<AtomicUsize>,
    /// The file last shown stays in the cache.
    shown: Option<Hold>,
    /// Fetches begun.
    begun: u64,
    /// Tests read files with their own reader.
    #[cfg(test)]
    reader: Option<ReaderFor>,
}

impl Session {
    /// Keeps previewed files in `cache` (the app, once at launch). With nobody signed in
    /// whatever is there goes now; else it is trimmed, off the UI thread.
    pub fn set_preview_cache(&mut self, cache: Cache, cx: &mut Context<Self>) {
        if self.engine.account().is_none() {
            cache.clear();
        } else {
            let trimmed = cache.clone();
            cx.background_executor()
                .spawn(async move { trimmed.trim(SystemTime::now()) })
                .detach();
        }
        self.previews.cache = Some(cache);
    }

    /// Whether files can be brought for a preview: somewhere to keep them, and a server to
    /// fetch from.
    #[must_use]
    pub fn can_preview(&self) -> bool {
        self.previews.cache.is_some() && self.host.base_url.is_some()
    }

    /// How many fetches have begun (tests: a file is never fetched twice).
    #[must_use]
    pub const fn preview_fetches(&self) -> u64 {
        self.previews.begun
    }

    /// Previews `file` at `target`, instead of whatever was asked for before: opened once it is
    /// here. Asked again while it is on its way, it stops.
    pub fn preview(&mut self, file: PreviewFile, target: PreviewTarget, cx: &mut Context<Self>) {
        let (true, Some(cache)) = (self.can_preview(), self.previews.cache.clone()) else {
            return;
        };
        let again = |w: &Wanted| w.file.file == file.file;
        let stop = self.previews.wanted.as_ref().is_some_and(again);
        self.let_go(cx);
        if stop {
            return;
        }
        if let Some(path) = self.local_copy(&file, &cache) {
            self.stands(file.file, None, cx);
            self.open(file, target, path, cx);
            return;
        }
        let on_save = self
            .engine
            .file_saves()
            .get(file.file)
            .is_some_and(FileSave::going);
        self.previews.wanted = Some(Wanted {
            file: file.clone(),
            target,
            on_save,
            after_save: false,
        });
        self.stands(file.file, Some(PreviewStep::Coming { got: 0 }), cx);
        if !on_save {
            self.fetch_preview(file, &cache, cx);
        }
    }

    /// `screen` (a channel's, a thread's) is gone: the file waited for there isn't any more.
    pub fn previews_left(&mut self, screen: EntityId, cx: &mut Context<Self>) {
        let there = |w: &Wanted| w.file.screen == screen;
        if self.previews.wanted.as_ref().is_some_and(there) {
            self.let_go(cx);
        }
    }

    /// The file waited for isn't any more: its card is at rest, and its fetch stops unless a
    /// Download takes it.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.previews.turn += 1;
        let Some(wanted) = self.previews.wanted.take() else {
            return;
        };
        let file = wanted.file.file;
        if let Some(p) = self.previews.running.get(&file)
            && !p.saving.load(Ordering::Relaxed)
        {
            p.stop.store(true, Ordering::Relaxed);
            self.previews.running.remove(&file);
        }
        self.stands(file, None, cx);
    }

    /// Tells the store how `file`'s preview stands.
    fn stands(&mut self, file: AttachmentId, step: Option<PreviewStep>, cx: &mut Context<Self>) {
        self.handle(Intent::Media(MediaIntent::PreviewStands(file, step)), cx);
    }

    /// `file`, whole on this device: saved to Downloads, or in the cache (touched).
    fn local_copy(&self, file: &PreviewFile, cache: &Cache) -> Option<PathBuf> {
        let saved = match self.engine.file_saves().get(file.file).map(|s| &s.state) {
            Some(SaveState::Saved { path }) => Some(PathBuf::from(path)),
            _ => None,
        };
        saved
            .filter(|p| whole(p, file.size_bytes))
            .or_else(|| cache.hit(file.file, &file.filename, file.size_bytes))
    }

    /// The reader `file` is fetched with.
    fn preview_reader(&self, file: &PreviewFile) -> Option<FileReader> {
        #[cfg(test)]
        if let Some(reader) = &self.previews.reader {
            return reader(file);
        }
        self.file_reader(file.file, file.size_bytes)
    }

    /// Fetches `file` into `cache` on a thread of its own, once fewer than [`FETCHES_MOST`]
    /// run; joined if it is on its way (for a Download).
    fn fetch_preview(&mut self, file: PreviewFile, cache: &Cache, cx: &mut Context<Self>) {
        if self.previews.running.contains_key(&file.file) {
            return;
        }
        let progress = Arc::<Progress>::default();
        let id = file.file;
        self.previews.running.insert(id, Arc::clone(&progress));
        self.previews.begun += 1;
        let reader = self.preview_reader(&file);
        let hold = cache.hold(id);
        let threads = Arc::clone(&self.previews.threads);
        cx.spawn(async move |this, cx| {
            while threads.load(Ordering::Relaxed) >= FETCHES_MOST {
                cx.background_executor().timer(LOOK_EVERY).await;
                let _ = this.update(cx, |s, cx| s.look_in(id, None, cx));
                if progress.stop.load(Ordering::Relaxed) {
                    progress.end();
                    return;
                }
            }
            let ended = spawn_fetch(reader, file, hold, &threads, &progress);
            let mut told = 0;
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                let result = match ended.try_recv() {
                    Ok(result) => Some(result),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(Err(SaveFailure::Unreachable)),
                };
                let got = progress.got.load(Ordering::Relaxed);
                let done = result.is_some();
                let went = this.update(cx, |s, cx| match result {
                    Some(result) => s.preview_fetched(id, &progress, result, cx),
                    None => s.look_in(id, (got != told).then_some(got), cx),
                });
                if went.is_err() {
                    progress.stop.store(true, Ordering::Relaxed);
                }
                if done || progress.stop.load(Ordering::Relaxed) {
                    return;
                }
                told = got;
            }
        })
        .detach();
    }

    /// A look at `file`'s fetch, `got` bytes in if that is news: let go if its window has closed.
    fn look_in(&mut self, file: AttachmentId, got: Option<u64>, cx: &mut Context<Self>) {
        let Some(wanted) = self
            .previews
            .wanted
            .as_ref()
            .filter(|w| w.file.file == file)
        else {
            return;
        };
        if !wanted.target.window_is_open(cx) {
            self.let_go(cx);
        } else if let Some(got) = got {
            self.stands(file, Some(PreviewStep::Coming { got }), cx);
        }
    }

    /// `file`'s fetch `progress` ended with `result`.
    fn preview_fetched(
        &mut self,
        file: AttachmentId,
        progress: &Arc<Progress>,
        result: Result<PathBuf, SaveFailure>,
        cx: &mut Context<Self>,
    ) {
        let ours = |p: &Arc<Progress>| Arc::ptr_eq(p, progress);
        if !self.previews.running.get(&file).is_some_and(ours) {
            return;
        }
        self.previews.running.remove(&file);
        let Some(wanted) = self.previews.wanted.take_if(|w| w.file.file == file) else {
            return;
        };
        match result {
            Ok(path) => {
                self.stands(file, None, cx);
                self.open(wanted.file, wanted.target, path, cx);
            }
            Err(why) => {
                // Asked for before its Download failed: the card keeps saying that, and its Try
                // again downloads.
                let save = self.engine.file_saves().get(file).map(|s| &s.state);
                let saves_say = wanted.after_save && matches!(save, Some(SaveState::Failed(_)));
                let step = (!saves_say).then_some(PreviewStep::Failed(why));
                self.stands(file, step, cx);
                let said =
                    words::preview_failed_spoken(&wanted.file.name, words::preview_failed(why));
                self.announce(said, true, cx);
            }
        }
    }

    /// A Download changed: the file waited for may be saved now, or its Download given up
    /// (then it is fetched). Once the change is told.
    pub(crate) fn saves_moved(&mut self, cx: &mut Context<Self>) {
        if !self.previews.wanted.as_ref().is_some_and(|w| w.on_save) {
            return;
        }
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = this.update(cx, |s, cx| s.follow_save(cx));
        });
    }

    fn follow_save(&mut self, cx: &mut Context<Self>) {
        let Some(cache) = self.previews.cache.clone() else {
            return;
        };
        let saves = self.engine.file_saves();
        let Some(mut wanted) = self
            .previews
            .wanted
            .take_if(|w| w.on_save && !saves.get(w.file.file).is_some_and(FileSave::going))
        else {
            return;
        };
        if let Some(path) = self.local_copy(&wanted.file, &cache) {
            self.stands(wanted.file.file, None, cx);
            self.open(wanted.file, wanted.target, path, cx);
        } else {
            wanted.on_save = false;
            wanted.after_save = true;
            let file = wanted.file.clone();
            self.previews.wanted = Some(wanted);
            self.fetch_preview(file, &cache, cx);
        }
    }

    /// `file` is here at `path`: shown at `target`, from a task of its own (the window may be
    /// mid-update now), unless something else is asked for first.
    fn open(
        &mut self,
        file: PreviewFile,
        target: PreviewTarget,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let turn = self.previews.turn;
        self.previews.shown = self.previews.cache.as_ref().map(|c| c.hold(file.file));
        cx.spawn(async move |this, cx| {
            let now = this.read_with(cx, |s, _| s.previews.turn);
            if now.ok() != Some(turn) {
                return;
            }
            match cx.update(|cx| target.open(&path, cx)) {
                PreviewOpened::Shown | PreviewOpened::Gone => {}
                PreviewOpened::Elsewhere => {
                    let _ = this.update(cx, |s, cx| {
                        s.announce(words::preview_ready(&file.name), false, cx);
                    });
                }
                PreviewOpened::KeyHeld => {
                    let again = target.clone();
                    let open = move |cx: &mut App| {
                        let _ = this.update(cx, |s, cx| {
                            if s.previews.turn == turn {
                                s.open(file, again, path, cx);
                            }
                        });
                    };
                    cx.update(|cx| target.when_let_go(open, cx));
                }
            }
        })
        .detach();
    }

    /// What a Download of `file` may take instead of asking the server: the cache's copy, or
    /// the one a preview is bringing (which then goes on, whatever becomes of the preview).
    pub(crate) fn kept_for_save(
        &self,
        file: AttachmentId,
        filename: &str,
        size_bytes: u64,
    ) -> Option<Kept> {
        let cache = self.previews.cache.clone()?;
        let coming = self.previews.running.get(&file).cloned();
        if let Some(p) = &coming {
            p.saving.store(true, Ordering::Relaxed);
        }
        Some(Kept::new(cache, file, filename, size_bytes, coming))
    }

    /// `file`'s Download is over or stopped: a fetch it took stops if no preview waits for it.
    pub(crate) fn save_let_go(&mut self, file: AttachmentId) {
        let Some(p) = self.previews.running.get(&file) else {
            return;
        };
        p.saving.store(false, Ordering::Relaxed);
        if !self
            .previews
            .wanted
            .as_ref()
            .is_some_and(|w| w.file.file == file)
        {
            p.stop.store(true, Ordering::Relaxed);
            self.previews.running.remove(&file);
        }
    }

    /// The person's session ended: every fetch stops and the cache is empty when this returns
    /// (the app may quit next). A preview still open can't be closed from here: GPUI offers no
    /// way to (docs/04 §9.6).
    pub(crate) fn forget_previews(&mut self) {
        let p = &mut self.previews;
        p.turn += 1;
        p.wanted = None;
        p.shown = None;
        for progress in std::mem::take(&mut p.running).into_values() {
            progress.stop.store(true, Ordering::Relaxed);
        }
        if let Some(cache) = &p.cache {
            cache.clear();
        }
    }
}

type Ended = mpsc::Receiver<Result<PathBuf, SaveFailure>>;

/// Starts `file`'s fetch on a thread counted in `threads` until it ends; how it ends.
fn spawn_fetch(
    reader: Option<FileReader>,
    file: PreviewFile,
    hold: Hold,
    threads: &Arc<AtomicUsize>,
    progress: &Arc<Progress>,
) -> Ended {
    let (end, ended) = mpsc::channel();
    let running = fetch::Running::new(threads, progress);
    let spawned = std::thread::Builder::new()
        .name("kizuna-preview".into())
        .spawn(move || {
            let result = fetch::fetch(reader.as_ref(), &hold, &file, running.progress());
            if result.is_ok() {
                hold.cache().trim(SystemTime::now());
            }
            drop(running);
            // The session may be gone, or the preview let go: unheard.
            let _ = end.send(result);
        });
    if let Err(e) = spawned {
        log_warn(&format!("starting a preview's download: {e}"));
    }
    ended
}

/// Whether the file at `path` is here whole.
fn whole(path: &Path, size_bytes: u64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == size_bytes)
}

#[cfg(test)]
pub(crate) use fetch::tests::serve as fetch_server;
#[cfg(test)]
pub(crate) use kept::tests::coming as kept_coming;

#[cfg(test)]
pub(crate) mod tests;
