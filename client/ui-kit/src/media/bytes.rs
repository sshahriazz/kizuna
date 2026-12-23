//! The encoded bytes of pictures read lately: a caller's loader (a download) runs once per
//! picture however many sizes of it are drawn, and each size is decoded from what it read. A
//! person's face is drawn at half a dozen sizes; without this each would download it again.
//!
//! Bounded: the [`KEPT_MAX`] bytes used last at most, none of a picture over [`ONE_MAX`] (a
//! photograph is drawn at one or two sizes, and would push every face out). Two sizes wanted at
//! once read once: the second waits for the first. Bytes that didn't decode are forgotten, so
//! "Try again" reads them anew. Used on the background executor only.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gpui::SharedString;

use super::source::{Fetch, Fetched};

/// The most bytes kept, all told (4 MB).
const KEPT_MAX: usize = 4 * 1024 * 1024;
/// The most bytes of one picture kept (1 MB).
const ONE_MAX: usize = 1024 * 1024;
/// The most pictures noted, read or being read.
const PICTURES_MAX: usize = 256;

/// One picture's bytes once read; locked while they are read, so another size waits.
type Cell = Arc<Mutex<Option<Arc<[u8]>>>>;

/// A picture noted.
#[derive(Default)]
struct Entry {
    cell: Cell,
    /// How many bytes it holds.
    size: usize,
    /// When it was last used, in [`Kept::uses`].
    used: u64,
}

#[derive(Default)]
struct Kept {
    entries: HashMap<SharedString, Entry>,
    bytes: usize,
    uses: u64,
}

impl Kept {
    fn drop_entry(&mut self, key: &SharedString) {
        if let Some(gone) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(gone.size);
        }
    }

    /// Within the limits again: the pictures used longest ago go.
    fn trim(&mut self) {
        while self.bytes > KEPT_MAX || self.entries.len() > PICTURES_MAX {
            let oldest = self.entries.iter().min_by_key(|(_, e)| e.used);
            let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
                return;
            };
            self.drop_entry(&oldest);
        }
    }
}

/// The bytes kept.
#[derive(Default)]
pub(crate) struct ReadBytes(Mutex<Kept>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ReadBytes {
    /// `key`'s bytes: those kept, else read with `fetch` (and kept, if small enough). Pixels a
    /// loader gives are its own to keep.
    ///
    /// # Errors
    /// `fetch`'s.
    pub(crate) fn read(
        &self,
        key: &SharedString,
        fetch: &Fetch,
        stop: &AtomicBool,
    ) -> Result<Fetched, String> {
        let cell = {
            let mut kept = lock(&self.0);
            kept.uses = kept.uses.saturating_add(1);
            let used = kept.uses;
            let entry = kept.entries.entry(key.clone()).or_default();
            entry.used = used;
            let cell = Arc::clone(&entry.cell);
            kept.trim();
            cell
        };
        let mut held = lock(&cell);
        if let Some(bytes) = &*held {
            return Ok(Fetched::Encoded(bytes.to_vec()));
        }
        let read = fetch(stop)?;
        if let Fetched::Encoded(bytes) = &read
            && bytes.len() <= ONE_MAX
        {
            *held = Some(Arc::from(bytes.as_slice()));
            drop(held);
            let mut kept = lock(&self.0);
            // Unless it was let go meanwhile.
            if let Some(entry) = kept.entries.get_mut(key)
                && Arc::ptr_eq(&entry.cell, &cell)
            {
                entry.size = bytes.len();
                kept.bytes = kept.bytes.saturating_add(bytes.len());
                kept.trim();
            }
        }
        Ok(read)
    }

    /// `key`'s bytes are no picture: read again next time.
    pub(crate) fn forget(&self, key: &SharedString) {
        lock(&self.0).drop_entry(key);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Reads `key` through `kept`, `size` bytes, counting in `reads`.
    fn read(kept: &ReadBytes, key: &str, size: usize, reads: &Arc<AtomicUsize>) -> usize {
        let count = Arc::clone(reads);
        let fetch = move |_: &AtomicBool| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Fetched::Encoded(vec![7; size]))
        };
        let key = SharedString::from(key.to_owned());
        match kept.read(&key, &fetch, &AtomicBool::new(false)) {
            Ok(Fetched::Encoded(bytes)) => bytes.len(),
            _ => 0,
        }
    }

    #[test]
    fn a_picture_is_read_once_and_the_kept_bytes_are_bounded() {
        let (kept, reads) = (ReadBytes::default(), Arc::default());
        assert_eq!(read(&kept, "a", 1000, &reads), 1000);
        assert_eq!(read(&kept, "a", 1000, &reads), 1000);
        assert_eq!(reads.load(Ordering::SeqCst), 1, "once");
        kept.forget(&"a".into());
        read(&kept, "a", 1000, &reads);
        assert_eq!(reads.load(Ordering::SeqCst), 2, "forgotten: again");
        // Too big to keep: read each time.
        read(&kept, "big", ONE_MAX + 1, &reads);
        read(&kept, "big", ONE_MAX + 1, &reads);
        assert_eq!(reads.load(Ordering::SeqCst), 4);
        // Past the limit, the one used longest ago goes.
        for n in 0..5 {
            read(&kept, &format!("m{n}"), ONE_MAX, &reads);
        }
        assert!(lock(&kept.0).bytes <= KEPT_MAX);
        let before = reads.load(Ordering::SeqCst);
        read(&kept, "m4", ONE_MAX, &reads);
        assert_eq!(reads.load(Ordering::SeqCst), before, "the latest is kept");
        read(&kept, "a", 1000, &reads);
        assert_eq!(reads.load(Ordering::SeqCst), before + 1, "the oldest went");
        for n in 0..1000 {
            read(&kept, &format!("s{n}"), 1, &reads);
        }
        assert!(lock(&kept.0).entries.len() <= PICTURES_MAX);
    }

    #[test]
    fn two_sizes_at_once_read_once_and_a_failed_read_is_tried_again() {
        let kept = ReadBytes::default();
        let reads = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&reads);
        let slow = move |_: &AtomicBool| {
            count.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20));
            Ok(Fetched::Encoded(vec![1]))
        };
        let key = SharedString::from("a");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| kept.read(&key, &slow, &AtomicBool::new(false)));
            }
        });
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        let key = SharedString::from("b");
        let failing = |_: &AtomicBool| Err("no".to_owned());
        assert!(kept.read(&key, &failing, &AtomicBool::new(false)).is_err());
        assert!(kept.read(&key, &slow, &AtomicBool::new(false)).is_ok());
    }
}
