//! A file streamed to a writer (a preview's file on disk), as [`FileReader::read`] reads it into
//! memory: its link waited for, a turned-away link asked for anew once.

use std::io::{Seek, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use kizuna_client_core::backend::media::MediaErrorCode;

use super::{FileReader, LINK_WAIT, ReadFailure};

impl FileReader {
    /// The file streamed into `out` (blocking) until `stop`: how many bytes. `out` is rewound
    /// before the second try. A failed write (the disk full) reads as `Unreachable`: the
    /// caller's writer tells it apart.
    pub(crate) fn read_into<W: Write + Seek>(
        &self,
        out: &mut W,
        stop: &AtomicBool,
    ) -> Result<u64, ReadFailure> {
        let read = self.try_read_into(out, stop);
        if read.is_err() && !stop.load(Ordering::Relaxed) {
            self.book.failed(self.file);
        }
        read
    }

    fn try_read_into<W: Write + Seek>(
        &self,
        out: &mut W,
        stop: &AtomicBool,
    ) -> Result<u64, ReadFailure> {
        let path = self
            .book
            .wait(self.file, None, Instant::now() + LINK_WAIT, stop)?;
        match self.stream(&path, out, stop) {
            Err(ReadFailure::TurnedAway) => {
                let again =
                    self.book
                        .wait(self.file, Some(&path), Instant::now() + LINK_WAIT, stop)?;
                out.rewind().map_err(|_| ReadFailure::Unreachable)?;
                self.stream(&again, out, stop)
            }
            done => done,
        }
    }

    /// The file's bytes streamed with `path`.
    fn stream(
        &self,
        path: &str,
        out: &mut impl Write,
        stop: &AtomicBool,
    ) -> Result<u64, ReadFailure> {
        // Its link may come just as it is stopped: the server isn't asked.
        if stop.load(Ordering::Relaxed) {
            return Err(ReadFailure::Unreachable);
        }
        kizuna_client_host_native::media::download(&self.base, path, out, self.max, stop).map_err(
            |f| match f.code {
                Some(MediaErrorCode::NotFound) => ReadFailure::TurnedAway,
                _ => ReadFailure::Unreachable,
            },
        )
    }
}

/// A reader of `file` from the server at `base`, its link `path` known (tests).
#[cfg(test)]
pub(crate) fn reader_serving(
    file: kizuna_client_core::backend::AttachmentId,
    base: String,
    path: &str,
    max: u64,
) -> FileReader {
    let book = std::sync::Arc::new(super::LinkBook::default());
    if let Ok(mut pages) = book.pages.lock() {
        pages.links.insert(
            file,
            super::Entry::Link {
                path: path.to_owned(),
                until: Instant::now() + std::time::Duration::from_secs(60),
            },
        );
    }
    FileReader {
        file,
        base,
        book,
        max,
    }
}
