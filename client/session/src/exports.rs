//! The engine's data export downloads, run off the UI thread (C25, slice
//! 14.1). Each [`Effect::DownloadExport`](kizuna_client_engine::Effect::DownloadExport)
//! creates the file the person chose and streams the archive into it on a
//! thread of its own (`kizuna_client_host_native::compliance`: never whole
//! in memory, with the session's token); a GPUI task looks in on it a few
//! times a second, hands the engine how far it got when that moved on
//! ([`ComplianceIntent::ExportProgress`]) and, once, how it ended
//! ([`ComplianceIntent::ExportDownloaded`]).
//! [`Effect::StopExport`](kizuna_client_engine::Effect::StopExport) sets its
//! stop flag: the download breaks off and its end goes unheard.
//!
//! The archive is written to a temporary file beside the one chosen
//! ([`partial_of`]), readable by its owner alone (0600 on Unix: it holds
//! the person's data), and renamed into place only once it is whole, its
//! size the one the export said; anything else removes it. The session's
//! token goes in a header, never in the URL, and is never logged.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use gpui::Context;
use kizuna_client_core::backend::DataRequestId;
use kizuna_client_core::backend::compliance::ExportFailure;
use kizuna_client_engine::{ComplianceIntent, Intent};

use crate::{Session, log_warn};

/// How often a running download is looked in on.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// The exports downloading now, by request.
#[derive(Default)]
pub(crate) struct Exports {
    running: BTreeMap<DataRequestId, Arc<AtomicBool>>,
}

type Ended = Result<u64, ExportFailure>;

impl Session {
    /// Downloads export `request` (`size_bytes` long) into the file at
    /// `into`, on a thread of its own. One of the same request still
    /// running is stopped first.
    pub(crate) fn start_export(
        &mut self,
        request: DataRequestId,
        into: String,
        size_bytes: u64,
        cx: &mut Context<Self>,
    ) {
        self.stop_export(request);
        let stop = Arc::new(AtomicBool::new(false));
        self.exports.running.insert(request, Arc::clone(&stop));
        let (end, ended) = mpsc::channel::<Ended>();
        let base = self.host.base_url.clone();
        let token = self.engine.account().map(|a| a.token.clone());
        let theirs = Arc::clone(&stop);
        let received = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&received);
        let spawned = std::thread::Builder::new()
            .name("kizuna-export".into())
            .spawn(move || {
                let result = save(
                    base.as_deref(),
                    token.as_deref(),
                    request,
                    &into,
                    size_bytes,
                    &theirs,
                    &counted,
                );
                // The session may be gone, or the download stopped: unheard.
                let _ = end.send(result);
            });
        if let Err(e) = spawned {
            // `end` went with the closure: the look below finds `ended`
            // disconnected and ends it as the server not reached.
            log_warn(&format!("starting an export's download: {e}"));
        }
        cx.spawn(async move |this, cx| {
            let mut told = 0;
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let result = match ended.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => {
                        let got = received.load(Ordering::Relaxed);
                        if got > told {
                            told = got;
                            let intent = ComplianceIntent::ExportProgress {
                                request,
                                received: got,
                            };
                            let _ = this.update(cx, |s, cx| {
                                s.handle(Intent::Compliance(intent), cx);
                            });
                        }
                        continue;
                    }
                    Err(TryRecvError::Disconnected) => Err(ExportFailure::Unreachable),
                };
                let went = this.update(cx, |s, cx| {
                    s.exports.forget(request, &stop);
                    let intent = ComplianceIntent::ExportDownloaded { request, result };
                    s.handle(Intent::Compliance(intent), cx);
                });
                if went.is_err() {
                    stop.store(true, Ordering::Relaxed);
                }
                return;
            }
        })
        .detach();
    }

    /// Stops downloading `request`, if it is: it breaks off, its end
    /// unheard.
    pub(crate) fn stop_export(&mut self, request: DataRequestId) {
        if let Some(stop) = self.exports.running.remove(&request) {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Exports {
    /// Forgets `request` if it is still the download `stop` (not one begun
    /// again since).
    fn forget(&mut self, request: DataRequestId, stop: &Arc<AtomicBool>) {
        if self
            .running
            .get(&request)
            .is_some_and(|running| Arc::ptr_eq(running, stop))
        {
            self.running.remove(&request);
        }
    }
}

/// Downloads export `request` from the server at `base` with `token` into
/// the file at `into` (blocking): through a temporary file beside it,
/// renamed into place once whole; a download that didn't finish leaves
/// no file behind.
fn save(
    base: Option<&str>,
    token: Option<&str>,
    request: DataRequestId,
    into: &str,
    size_bytes: u64,
    stop: &AtomicBool,
    received: &AtomicU64,
) -> Ended {
    let (Some(base), Some(token)) = (base, token) else {
        return Err(ExportFailure::Unreachable);
    };
    let into = Path::new(into);
    let partial = partial_of(into).ok_or(ExportFailure::Unwritable)?;
    let file = create_private(&partial).map_err(|_| ExportFailure::Unwritable)?;
    let mut file = BufWriter::new(file);
    let mut counted = Counted {
        into: &mut file,
        received,
    };
    let done = kizuna_client_host_native::compliance::download_export(
        base,
        token,
        request,
        &mut counted,
        size_bytes,
        stop,
    )
    .and_then(|written| {
        if written != size_bytes {
            return Err(ExportFailure::Unreachable);
        }
        let file = file.into_inner().map_err(|_| ExportFailure::Unwritable)?;
        file.sync_all().map_err(|_| ExportFailure::Unwritable)?;
        drop(file);
        std::fs::rename(&partial, into).map_err(|_| ExportFailure::Unwritable)?;
        Ok(written)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    done
}

/// A writer that counts the bytes through it, for the page's progress.
struct Counted<'a, W> {
    into: W,
    received: &'a AtomicU64,
}

impl<W: Write> Write for Counted<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.into.write(buf)?;
        self.received.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.into.flush()
    }
}

/// Where export `into` is written until it is whole: a hidden file beside
/// it (`.name.part`), so the rename stays on one disk. `None` for a path
/// with no file name.
fn partial_of(into: &Path) -> Option<PathBuf> {
    let name = into.file_name()?.to_str()?;
    Some(into.with_file_name(format!(".{name}.part")))
}

/// A new file at `path`, readable and writable by its owner alone (0600 on
/// Unix), never an existing one (a stale one is removed first).
fn create_private(path: &Path) -> io::Result<File> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder of this test's own under the system's temporary one.
    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kizuna-exports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_export_is_written_beside_the_chosen_file_under_a_hidden_name() {
        let into = Path::new("/tmp/out/kizuna-export.zip");
        assert_eq!(
            partial_of(into),
            Some(PathBuf::from("/tmp/out/.kizuna-export.zip.part"))
        );
        assert_eq!(partial_of(Path::new("/")), None);
    }

    #[test]
    fn the_partial_file_is_new_and_its_owner_s_alone() {
        let dir = folder("private");
        let path = dir.join(".x.part");
        std::fs::write(&path, b"stale").unwrap();
        let file = create_private(&path).unwrap();
        assert_eq!(file.metadata().unwrap().len(), 0, "the stale one replaced");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = file.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        drop(file);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The export endpoint, answering one request with `body` (as long as
    /// it says).
    fn serving(body: &'static [u8]) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = [0u8; 4096];
            let _ = stream.read(&mut asked);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });
        base
    }

    #[test]
    fn a_whole_export_is_renamed_into_place_owner_only() {
        const ARCHIVE: &[u8] = b"PK\x05\x06 eighteen more bytes";
        let dir = folder("whole");
        let into = dir.join("export.zip");
        let stop = AtomicBool::new(false);
        let got = AtomicU64::new(0);
        let size = u64::try_from(ARCHIVE.len()).unwrap();
        let ended = save(
            Some(&serving(ARCHIVE)),
            Some("tok"),
            DataRequestId::from_u128(1),
            into.to_str().unwrap(),
            size,
            &stop,
            &got,
        );
        assert_eq!(ended, Ok(size));
        assert_eq!(got.load(Ordering::Relaxed), size, "counted as it came");
        assert_eq!(std::fs::read(&into).unwrap(), ARCHIVE);
        assert!(!partial_of(&into).unwrap().exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&into).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_short_export_leaves_no_file() {
        let dir = folder("short");
        let into = dir.join("export.zip");
        let stop = AtomicBool::new(false);
        let ended = save(
            Some(&serving(b"PK\x05\x06")),
            Some("tok"),
            DataRequestId::from_u128(1),
            into.to_str().unwrap(),
            22,
            &stop,
            &AtomicU64::new(0),
        );
        assert_eq!(ended, Err(ExportFailure::Unreachable));
        assert!(!into.exists());
        assert!(!partial_of(&into).unwrap().exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_download_that_fails_leaves_no_file() {
        let dir = folder("fails");
        let into = dir.join("export.zip");
        let stop = AtomicBool::new(false);
        // Nothing listens on port 9 here: the server isn't reached.
        let ended = save(
            Some("http://127.0.0.1:9"),
            Some("tok"),
            DataRequestId::from_u128(1),
            into.to_str().unwrap(),
            22,
            &stop,
            &AtomicU64::new(0),
        );
        assert_eq!(ended, Err(ExportFailure::Unreachable));
        assert!(!into.exists());
        assert!(!partial_of(&into).unwrap().exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
