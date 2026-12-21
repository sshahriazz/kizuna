//! The engine's file downloads, run off the UI thread (C24, slice 11.1).
//! Each [`Effect::SaveFile`](kizuna_client_engine::Effect::SaveFile)
//! writes its file into the person's Downloads folder on a thread of its
//! own (`kizuna_client_host_native::media::download`: streamed, never
//! whole in memory); a GPUI task looks in on it a few times a second,
//! handing the engine how far it got ([`MediaIntent::SaveProgress`]) and,
//! once, how it ended ([`MediaIntent::SaveFinished`]).
//! [`Effect::StopSave`](kizuna_client_engine::Effect::StopSave) sets its
//! stop flag: the download breaks off and its end goes unheard.
//!
//! The file is written to a temporary file of its own beside where it
//! goes, marked as downloaded from the internet, and placed under a free
//! name only once it is whole, its size the one its message said;
//! anything else removes that temporary file (`save_file`). Its name is
//! the message's, made safe for a file name. A write that fails (the disk
//! full) is "couldn't save", not "couldn't download".

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use gpui::Context;
use kizuna_client_core::backend::AttachmentId;
use kizuna_client_core::backend::media::MediaErrorCode;
use kizuna_client_engine::{Intent, LinkPath, MediaIntent};
use kizuna_client_store::SaveFailure;

use crate::folders::downloads_folder;
use crate::save_file::{self, safe_name};
use crate::{Session, log_warn};

/// How often a running download is looked in on.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// The downloads writing now, by file.
#[derive(Default)]
pub(crate) struct Saves {
    running: BTreeMap<AttachmentId, Arc<Shared>>,
}

/// What a download's thread and the session share.
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    got: AtomicU64,
}

type Ended = Result<String, SaveFailure>;

impl Session {
    /// Downloads `file` (`size_bytes` long) from `path` into the Downloads
    /// folder as `filename`, on a thread of its own. One of the same file
    /// still running is stopped first.
    pub(crate) fn start_save(
        &mut self,
        file: AttachmentId,
        path: LinkPath,
        filename: &str,
        size_bytes: u64,
        cx: &mut Context<Self>,
    ) {
        self.stop_save(file);
        let shared = Arc::new(Shared::default());
        self.saves.running.insert(file, Arc::clone(&shared));
        let (end, ended) = mpsc::channel::<Ended>();
        let base = self.host.base_url.clone();
        let theirs = Arc::clone(&shared);
        let name = safe_name(filename);
        let spawned = std::thread::Builder::new()
            .name("kizuna-save".into())
            .spawn(move || {
                let folder = downloads_folder();
                save_file::sweep_once(&folder);
                let result = save(
                    base.as_deref(),
                    &path.0,
                    &folder,
                    (file, &name),
                    size_bytes,
                    &theirs,
                );
                // The session may be gone, or the download stopped: unheard.
                let _ = end.send(result);
            });
        if let Err(e) = spawned {
            log_warn(&format!("starting a download: {e}"));
        }
        cx.spawn(async move |this, cx| {
            let mut told = 0;
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                let result = match ended.try_recv() {
                    Ok(result) => Some(result),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(Err(SaveFailure::Unreachable)),
                };
                let got = shared.got.load(Ordering::Relaxed);
                let done = result.is_some();
                let went = this.update(cx, |s, cx| {
                    let intent = match result {
                        Some(result) => {
                            s.saves.forget(file, &shared);
                            MediaIntent::SaveFinished { file, result }
                        }
                        None if got != told => MediaIntent::SaveProgress { file, got },
                        None => return,
                    };
                    s.handle(Intent::Media(intent), cx);
                });
                if went.is_err() {
                    shared.stop.store(true, Ordering::Relaxed);
                }
                if done || went.is_err() {
                    return;
                }
                told = got;
            }
        })
        .detach();
    }

    /// Stops downloading `file`, if it is: it breaks off, its end unheard.
    pub(crate) fn stop_save(&mut self, file: AttachmentId) {
        if let Some(shared) = self.saves.running.remove(&file) {
            shared.stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Saves {
    /// Forgets `file` if it is still the download `shared`.
    fn forget(&mut self, file: AttachmentId, shared: &Arc<Shared>) {
        if self
            .running
            .get(&file)
            .is_some_and(|running| Arc::ptr_eq(running, shared))
        {
            self.running.remove(&file);
        }
    }
}

/// Downloads `path` from the server at `base` into `folder` as `name`
/// (`file`'s, blocking): through a temporary file of its own, placed
/// under a free name once whole. The path written, or why not; a
/// download that didn't finish leaves no file behind.
fn save(
    base: Option<&str>,
    path: &str,
    folder: &Path,
    (file, name): (AttachmentId, &str),
    size_bytes: u64,
    shared: &Shared,
) -> Ended {
    let Some(base) = base else {
        return Err(SaveFailure::Unreachable);
    };
    // No home folder known: nowhere to put it.
    if !folder.is_absolute() {
        return Err(SaveFailure::Unwritable);
    }
    let temp = save_file::temp_in(folder, file).map_err(|_| SaveFailure::Unwritable)?;
    let mut writer = Counted {
        inner: BufWriter::new(temp.file),
        shared,
        failed: false,
    };
    let read = kizuna_client_host_native::media::download(
        base,
        path,
        &mut writer,
        size_bytes,
        &shared.stop,
    );
    let done = read
        .map_err(|f| failure(f.code, writer.failed))
        .and_then(|written| {
            if written != size_bytes {
                return Err(SaveFailure::Unreachable);
            }
            let file = writer
                .inner
                .into_inner()
                .map_err(|_| SaveFailure::Unwritable)?;
            file.sync_all().map_err(|_| SaveFailure::Unwritable)?;
            drop(file);
            if let Err(e) = save_file::quarantine(&temp.path) {
                log_warn(&format!("marking a download as from the internet: {e}"));
            }
            let into =
                save_file::place(&temp.path, folder, name).map_err(|_| SaveFailure::Unwritable)?;
            Ok(into.to_string_lossy().into_owned())
        });
    if done.is_err() {
        let _ = std::fs::remove_file(&temp.path);
    }
    done
}

/// Why a download that broke off failed: its write (the disk full, the
/// folder gone) is the device's; else the server's answer.
fn failure(code: Option<MediaErrorCode>, write_failed: bool) -> SaveFailure {
    match code {
        _ if write_failed => SaveFailure::Unwritable,
        Some(MediaErrorCode::NotFound) => SaveFailure::Unavailable,
        _ => SaveFailure::Unreachable,
    }
}

/// A writer that counts what it wrote into `shared`.
struct Counted<'a> {
    inner: BufWriter<File>,
    shared: &'a Shared,
    /// A write failed (the disk full).
    failed: bool,
}

impl Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf).inspect_err(|_| self.failed = true)?;
        self.shared
            .got
            .fetch_add(u64::try_from(n).unwrap_or(u64::MAX), Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush().inspect_err(|_| self.failed = true)
    }
}

#[cfg(test)]
#[path = "saves_tests.rs"]
mod tests;
