//! The encoded bytes of pictures read lately: a caller's loader (a download) runs once per
//! picture however many sizes of it are drawn, and each size is decoded from what it read. A
//! person's face is drawn at half a dozen sizes; without this each would download it again.
//!
//! Bounded: the [`KEPT_MAX`] bytes used last at most, none of a picture over [`ONE_MAX`] (a
//! photograph is drawn at one or two sizes, and would push every face out). Only bytes are
//! noted: pixels a loader gives, a read that failed and a picture too big to keep take no room.
//! Bytes that didn't decode are forgotten, so "Try again" reads them anew. The store loads one
//! size of a picture at a time (`Media::pump`), so two sizes never read at once. Used on the
//! background executor only.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gpui::SharedString;

use super::source::{Fetch, Fetched};

/// The most bytes kept, all told (4 MB).
const KEPT_MAX: usize = 4 * 1024 * 1024;
/// The most bytes of one picture kept (1 MB).
const ONE_MAX: usize = 1024 * 1024;

/// A picture's bytes, and when they were last used, in [`Kept::uses`].
struct Entry {
    bytes: Arc<[u8]>,
    used: u64,
}

#[derive(Default)]
struct Kept {
    entries: HashMap<SharedString, Entry>,
    bytes: usize,
    uses: u64,
}

impl Kept {
    /// `key`'s bytes, used now.
    fn get(&mut self, key: &SharedString) -> Option<Arc<[u8]>> {
        self.uses = self.uses.saturating_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.used = self.uses;
        Some(Arc::clone(&entry.bytes))
    }

    fn forget(&mut self, key: &SharedString) {
        if let Some(gone) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(gone.bytes.len());
        }
    }

    /// Keeps `bytes` for `key`; past the limit, those used longest ago go.
    fn keep(&mut self, key: &SharedString, bytes: Arc<[u8]>) {
        self.forget(key);
        self.uses = self.uses.saturating_add(1);
        self.bytes = self.bytes.saturating_add(bytes.len());
        let used = self.uses;
        self.entries.insert(key.clone(), Entry { bytes, used });
        while self.bytes > KEPT_MAX {
            let oldest = self.entries.iter().min_by_key(|(_, e)| e.used);
            let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
                return;
            };
            self.forget(&oldest);
        }
    }
}

/// The bytes kept.
#[derive(Default)]
pub(crate) struct ReadBytes(Mutex<Kept>);

impl ReadBytes {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `key`'s bytes: those kept, else read with `fetch` (and kept, if small enough). Nothing is
    /// held while it reads. Pixels a loader gives are its own to keep.
    ///
    /// # Errors
    /// `fetch`'s.
    pub(crate) fn read(
        &self,
        key: &SharedString,
        fetch: &Fetch,
        stop: &AtomicBool,
    ) -> Result<Fetched, String> {
        let kept = self.kept().get(key);
        if let Some(bytes) = kept {
            return Ok(Fetched::Encoded(bytes.to_vec()));
        }
        let read = fetch(stop)?;
        if let Fetched::Encoded(bytes) = &read
            && bytes.len() <= ONE_MAX
        {
            self.kept().keep(key, Arc::from(bytes.as_slice()));
        }
        Ok(read)
    }

    /// `key`'s bytes are no picture: read again next time.
    pub(crate) fn forget(&self, key: &SharedString) {
        self.kept().forget(key);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local!(static READS: Cell<usize> = const { Cell::new(0) });

    /// Reads `key` through `kept`, `size` bytes; whether it had to fetch them.
    fn fetched(kept: &ReadBytes, key: &str, size: usize) -> bool {
        let before = READS.get();
        let fetch = move |_: &AtomicBool| {
            READS.set(READS.get() + 1);
            Ok(Fetched::Encoded(vec![7; size]))
        };
        let read = kept.read(&key.to_owned().into(), &fetch, &AtomicBool::new(false));
        assert!(matches!(read, Ok(Fetched::Encoded(bytes)) if bytes.len() == size));
        READS.get() > before
    }

    #[test]
    fn a_picture_is_read_once_and_the_kept_bytes_are_bounded() {
        let kept = ReadBytes::default();
        assert!(fetched(&kept, "a", 1000));
        assert!(!fetched(&kept, "a", 1000), "once");
        kept.forget(&"a".into());
        assert!(fetched(&kept, "a", 1000), "forgotten: again");
        // Too big to keep: read each time.
        assert!(fetched(&kept, "big", ONE_MAX + 1));
        assert!(fetched(&kept, "big", ONE_MAX + 1));
        // Past the limit, the one used longest ago goes.
        for n in 0..5 {
            fetched(&kept, &format!("m{n}"), ONE_MAX);
        }
        assert!(kept.kept().bytes <= KEPT_MAX);
        assert!(!fetched(&kept, "m4", ONE_MAX), "the latest is kept");
        assert!(fetched(&kept, "a", 1000), "the oldest went");
    }

    /// What keeps no bytes (emoji art's pixels, a big photograph, a failed or stopped read)
    /// takes no room and pushes no face out.
    #[test]
    fn what_keeps_no_bytes_takes_no_room() {
        let kept = ReadBytes::default();
        fetched(&kept, "face", 1000);
        let stop = AtomicBool::new(false);
        for n in 0..1000 {
            let key: SharedString = format!("s{n}").into();
            let pixels = |_: &AtomicBool| {
                Ok(Fetched::Pixels {
                    width: 1,
                    height: 1,
                    pixels: vec![0; 4],
                })
            };
            assert!(kept.read(&key, &pixels, &stop).is_ok());
            assert!(kept.read(&key, &|_| Err("no".to_owned()), &stop).is_err());
        }
        assert_eq!(kept.kept().entries.len(), 1);
        assert!(!fetched(&kept, "face", 1000), "still kept");
    }
}
