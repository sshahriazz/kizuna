//! A Download taking the cache's copy of its file instead of asking the server for it again:
//! the copy a preview left there, or the one it is bringing now, waited for.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use kizuna_client_core::backend::AttachmentId;

use super::cache::Cache;
use super::fetch::Progress;

/// How often the copy on its way is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// Where a Download finds its file on this device, if it does.
#[derive(Debug)]
pub(crate) struct Kept {
    cache: Cache,
    file: AttachmentId,
    filename: String,
    size_bytes: u64,
    /// A preview's fetch of it, on its way.
    coming: Option<Arc<Progress>>,
}

impl Kept {
    pub(super) fn new(
        cache: Cache,
        file: AttachmentId,
        filename: &str,
        size_bytes: u64,
        coming: Option<Arc<Progress>>,
    ) -> Self {
        Self {
            cache,
            file,
            filename: filename.to_owned(),
            size_bytes,
            coming,
        }
    }

    /// The whole copy, open (blocking while it comes, `got` telling how far, never less than
    /// before, until `stop`); `None` if there is none, and the server is to be asked (unless
    /// stopped).
    pub(crate) fn open(&self, got: &AtomicU64, stop: &AtomicBool) -> Option<File> {
        if let Some(coming) = &self.coming {
            while !coming.ended.load(Ordering::Acquire) {
                if stop.load(Ordering::Relaxed) {
                    return None;
                }
                got.fetch_max(coming.got.load(Ordering::Relaxed), Ordering::Relaxed);
                std::thread::sleep(LOOK_EVERY);
            }
        }
        let path: PathBuf = self.cache.hit(self.file, &self.filename, self.size_bytes)?;
        File::open(path).ok()
    }
}

#[cfg(test)]
#[path = "kept_tests.rs"]
pub(crate) mod tests;
