//! Fetching one file for the previewer, off the UI thread (blocking): from the cache when it is
//! there whole (no request at all), else streamed from the server into the cache's temporary
//! file through the file's [`FileReader`] (its link waited for, a turned-away link asked for
//! anew once), checked for its size, then put in place.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use kizuna_client_store::SaveFailure;

use super::PreviewFile;
use super::cache::Hold;
use crate::pictures::{FileReader, ReadFailure};

/// What a fetch's thread and the session share.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub stop: AtomicBool,
    pub got: AtomicU64,
    /// The thread is done (or never started): whatever it brought is in place.
    pub ended: AtomicBool,
    /// A Download takes it too: it goes on when no preview waits for it.
    pub saving: AtomicBool,
}

impl Progress {
    pub(super) fn end(&self) {
        self.ended.store(true, Ordering::Release);
    }
}

/// A fetch's thread, counted while it lives; dropped, it has ended (a panic too).
pub(super) struct Running {
    threads: Arc<AtomicUsize>,
    progress: Arc<Progress>,
}

impl Running {
    pub(super) fn new(threads: &Arc<AtomicUsize>, progress: &Arc<Progress>) -> Self {
        threads.fetch_add(1, Ordering::Relaxed);
        Self {
            threads: Arc::clone(threads),
            progress: Arc::clone(progress),
        }
    }

    pub(super) fn progress(&self) -> &Progress {
        &self.progress
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.threads.fetch_sub(1, Ordering::Relaxed);
        self.progress.end();
    }
}

/// `file`, here whole: from the cache of `hold`, else read by `reader` into it. Where it is.
pub(crate) fn fetch(
    reader: Option<&FileReader>,
    hold: &Hold,
    file: &PreviewFile,
    progress: &Progress,
) -> Result<PathBuf, SaveFailure> {
    if let Some(hit) = hold.cache().hit(file.file, &file.filename, file.size_bytes) {
        return Ok(hit);
    }
    let reader = reader.ok_or(SaveFailure::Unreachable)?;
    let temp = hold.temp().map_err(|_| SaveFailure::Unwritable)?;
    let mut out = Counted {
        inner: BufWriter::new(temp.file),
        got: &progress.got,
        failed: false,
    };
    let read = reader.read_into(&mut out, &progress.stop);
    let done = read
        .map_err(|why| match why {
            _ if out.failed => SaveFailure::Unwritable,
            ReadFailure::Refused => SaveFailure::Unavailable,
            ReadFailure::TurnedAway | ReadFailure::Unreachable => SaveFailure::Unreachable,
        })
        .and_then(|written| {
            if written != file.size_bytes {
                return Err(SaveFailure::Unreachable);
            }
            let whole = out
                .inner
                .into_inner()
                .map_err(|_| SaveFailure::Unwritable)?;
            // Shorter than a first try that was turned away part of the way.
            whole
                .set_len(written)
                .and_then(|()| whole.sync_all())
                .map_err(|_| SaveFailure::Unwritable)?;
            drop(whole);
            hold.place(&temp.path, &file.filename)
                .map_err(|_| SaveFailure::Unwritable)
        });
    if done.is_err() {
        hold.discard(&temp.path);
    }
    done
}

/// A writer that counts what it wrote into `got`, and starts over from nothing when rewound
/// (a second try after a turned-away link).
struct Counted<'a> {
    inner: BufWriter<File>,
    got: &'a AtomicU64,
    /// A write failed (the disk full).
    failed: bool,
}

impl Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf).inspect_err(|_| self.failed = true)?;
        self.got
            .fetch_add(u64::try_from(n).unwrap_or(u64::MAX), Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush().inspect_err(|_| self.failed = true)
    }
}

impl Seek for Counted<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = self.inner.seek(to)?;
        self.got.store(at, Ordering::Relaxed);
        Ok(at)
    }
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
pub(crate) mod tests;
