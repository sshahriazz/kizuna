//! Reading a file's bytes to show it (C24; slices 11.1, 11.2): an image
//! attachment, its preview. Views draw pictures through the kit's picture
//! cache, whose loader runs on a background thread
//! ([`Session::file_reader`]); the reader waits there for the file's
//! download link, then reads the file with it, at most the bytes asked.
//!
//! - **The link book** ([`LinkBook`]): the download links store, mirrored
//!   each time [`Topic::Downloads`](kizuna_client_engine::Topic::Downloads)
//!   changes, so a reader off the UI thread can wait for a link the view
//!   asked for (`MediaIntent::ShowFiles`) without touching the engine.
//! - **Bounded.** A view reads a picture only once its link is known
//!   (the channel model's `ready`), so a reader rarely waits; when it
//!   does (a link renewed as it expired) it waits at most [`LINK_WAIT`].
//!   It reads at most the bytes it was given: what a preview may be, or
//!   an original the view chose to show whole.
//! - **Failures are the view's** to offer again ("Try again"): a link
//!   turned away comes back as such ([`ReadFailure::TurnedAway`]), and the
//!   view tells the engine (`MediaIntent::DownloadFailed`).

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use kizuna_client_core::backend::AttachmentId;
use kizuna_client_core::backend::media::MediaErrorCode;
use kizuna_client_core::time::Moment;
use kizuna_client_store::Downloads;

use crate::Session;

/// The longest a reader waits for its file's link.
pub const LINK_WAIT: Duration = Duration::from_secs(5);

/// What a reader knows of a file's link.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// The download endpoint's path with its token.
    Link(String),
    /// The person may not read it.
    Refused,
}

/// The download links, shared with the readers off the UI thread.
#[derive(Default)]
pub(crate) struct LinkBook {
    links: Mutex<BTreeMap<AttachmentId, Entry>>,
    changed: Condvar,
}

// The links carry tokens: never shown.
impl std::fmt::Debug for LinkBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkBook(..)")
    }
}

impl LinkBook {
    /// The book as `downloads` stands at `now`; waiting readers look again.
    pub(crate) fn refresh(&self, downloads: &Downloads, now: Moment) {
        let mut next: BTreeMap<AttachmentId, Entry> = downloads
            .good(now)
            .map(|(file, path)| (file, Entry::Link(path.to_owned())))
            .collect();
        next.extend(downloads.refused_files().map(|f| (f, Entry::Refused)));
        if let Ok(mut links) = self.links.lock() {
            *links = next;
        }
        self.changed.notify_all();
    }

    /// `file`'s link, waiting until `deadline` for one.
    fn wait(&self, file: AttachmentId, deadline: Instant) -> Result<String, ReadFailure> {
        let Ok(mut links) = self.links.lock() else {
            return Err(ReadFailure::Unreachable);
        };
        loop {
            match links.get(&file) {
                Some(Entry::Link(path)) => return Ok(path.clone()),
                Some(Entry::Refused) => return Err(ReadFailure::Refused),
                None => {}
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ReadFailure::Unreachable);
            }
            links = match self.changed.wait_timeout(links, left) {
                Ok((links, _)) => links,
                Err(_) => return Err(ReadFailure::Unreachable),
            };
        }
    }
}

/// Why a file's bytes didn't come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadFailure {
    /// The person may not read it now.
    Refused,
    /// Its link was turned away (out of date): ask for a new one.
    TurnedAway,
    /// No link came in time, the server wasn't reached, or it was bigger
    /// than asked.
    Unreachable,
}

impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Refused => "the file isn't the person's to read",
            Self::TurnedAway => "its download link was turned away",
            Self::Unreachable => "the file couldn't be read",
        })
    }
}

/// Reads one file's bytes, off the UI thread: cheap to clone, `Send`.
#[derive(Clone)]
pub struct FileReader {
    file: AttachmentId,
    base: String,
    book: Arc<LinkBook>,
    max: u64,
}

impl std::fmt::Debug for FileReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileReader")
            .field("file", &self.file)
            .field("max", &self.max)
            .finish_non_exhaustive()
    }
}

impl FileReader {
    /// The file read.
    #[must_use]
    pub const fn file(&self) -> AttachmentId {
        self.file
    }

    /// The file's bytes (blocking: run it off the UI thread): once its
    /// link is known (waiting up to [`LINK_WAIT`]), read with it.
    ///
    /// # Errors
    /// Why not ([`ReadFailure`]).
    pub fn read(&self) -> Result<Vec<u8>, ReadFailure> {
        let path = self.book.wait(self.file, Instant::now() + LINK_WAIT)?;
        let mut bytes = Vec::new();
        let stop = AtomicBool::new(false);
        kizuna_client_host_native::media::download(&self.base, &path, &mut bytes, self.max, &stop)
            .map_err(|f| match f.code {
                Some(MediaErrorCode::NotFound) => ReadFailure::TurnedAway,
                _ => ReadFailure::Unreachable,
            })?;
        Ok(bytes)
    }
}

impl Session {
    /// A reader of `file`'s bytes, at most `max` of them (a preview's
    /// limit, or the size of an original shown whole); `None` without a
    /// server to read from. The view also says it shows the file
    /// (`MediaIntent::ShowFiles`), so its link is asked for.
    #[must_use]
    pub fn file_reader(&self, file: AttachmentId, max: u64) -> Option<FileReader> {
        let base = self.host.base_url.clone()?;
        Some(FileReader {
            file,
            base,
            book: Arc::clone(&self.links),
            max,
        })
    }

    /// The link book mirrors the download links store at `now`.
    pub(crate) fn refresh_links(&self, now: Moment) {
        self.links.refresh(self.engine.downloads(), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_waits_for_its_link_or_its_refusal() {
        let book = Arc::new(LinkBook::default());
        let (cat, dog) = (AttachmentId::from_u128(1), AttachmentId::from_u128(2));
        let theirs = Arc::clone(&book);
        let waiting =
            std::thread::spawn(move || theirs.wait(cat, Instant::now() + Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(20));
        if let Ok(mut links) = book.links.lock() {
            links.insert(cat, Entry::Link("/v1/media/files/cat?token=t".into()));
            links.insert(dog, Entry::Refused);
        }
        book.changed.notify_all();
        assert_eq!(
            waiting.join().ok(),
            Some(Ok("/v1/media/files/cat?token=t".to_owned()))
        );
        assert_eq!(book.wait(dog, Instant::now()), Err(ReadFailure::Refused));
        let none = AttachmentId::from_u128(3);
        assert_eq!(
            book.wait(none, Instant::now()),
            Err(ReadFailure::Unreachable)
        );
        assert_eq!(format!("{book:?}"), "LinkBook(..)", "tokens never shown");
    }
}
