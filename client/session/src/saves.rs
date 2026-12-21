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
//! The file is written to a hidden temporary file beside where it goes
//! (`.name.part`) and renamed into place only once it is whole, its size
//! the one its message said; anything else removes it. Its name is the
//! message's, made safe for a file name (no folders, no hidden or empty
//! name), and kept unique in the folder ("report (2).pdf").

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use gpui::Context;
use kizuna_client_core::backend::AttachmentId;
use kizuna_client_core::backend::media::MediaErrorCode;
use kizuna_client_engine::{Intent, LinkPath, MediaIntent};
use kizuna_client_store::SaveFailure;

use crate::{Session, log_warn};

/// How often a running download is looked in on.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The name a file without a usable one is saved under.
const NAMELESS: &str = "Download";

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
                let result = save(
                    base.as_deref(),
                    &path.0,
                    &folder,
                    &name,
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

/// The person's Downloads folder, else their home folder.
fn downloads_folder() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

/// `filename` as a file name of its own: its last part only, without
/// characters a file system refuses or that hide it; [`NAMELESS`] if
/// nothing is left.
pub(crate) fn safe_name(filename: &str) -> String {
    let last = filename.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .map(|c| match c {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() {
        NAMELESS.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// A path in `folder` for `name` not taken yet: the name itself, else
/// "name (2).ext", "name (3).ext", and so on.
pub(crate) fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    };
    (2..)
        .map(|n| {
            let numbered = match ext {
                Some(ext) => format!("{stem} ({n}).{ext}"),
                None => format!("{stem} ({n})"),
            };
            folder.join(numbered)
        })
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Where `into` is written until it is whole: a hidden file beside it.
fn partial_of(into: &Path) -> Option<PathBuf> {
    let name = into.file_name()?.to_str()?;
    Some(into.with_file_name(format!(".{name}.part")))
}

/// Downloads `path` from the server at `base` into `folder` as `name`
/// (blocking): through a temporary file, renamed into place once whole.
/// The path written, or why not; a download that didn't finish leaves no
/// file behind.
fn save(
    base: Option<&str>,
    path: &str,
    folder: &Path,
    name: &str,
    size_bytes: u64,
    shared: &Shared,
) -> Ended {
    let Some(base) = base else {
        return Err(SaveFailure::Unreachable);
    };
    let into = free_path(folder, name);
    let partial = partial_of(&into).ok_or(SaveFailure::Unwritable)?;
    let file = create_new(&partial).map_err(|_| SaveFailure::Unwritable)?;
    let mut writer = Counted {
        inner: BufWriter::new(file),
        shared,
    };
    let done = kizuna_client_host_native::media::download(
        base,
        path,
        &mut writer,
        size_bytes,
        &shared.stop,
    )
    .map_err(|f| match f.code {
        Some(MediaErrorCode::NotFound) => SaveFailure::Unavailable,
        _ => SaveFailure::Unreachable,
    })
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
        // Taken meanwhile: the next free name.
        let into = if into.exists() {
            free_path(folder, name)
        } else {
            into
        };
        std::fs::rename(&partial, &into).map_err(|_| SaveFailure::Unwritable)?;
        Ok(into.to_string_lossy().into_owned())
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    done
}

/// A new file at `path`, never an existing one (a stale one is removed
/// first).
fn create_new(path: &Path) -> io::Result<File> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// A writer that counts what it wrote into `shared`.
struct Counted<'a> {
    inner: BufWriter<File>,
    shared: &'a Shared,
}

impl Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.shared
            .got
            .fetch_add(u64::try_from(n).unwrap_or(u64::MAX), Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kizuna-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_name_is_made_safe_for_a_file() {
        assert_eq!(safe_name("report.pdf"), "report.pdf");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("a\\b\\c.txt"), "c.txt");
        assert_eq!(safe_name(".hidden"), "hidden");
        assert_eq!(safe_name("a:b?.png"), "a_b_.png");
        assert_eq!(safe_name("  "), NAMELESS);
        assert_eq!(safe_name(""), NAMELESS);
        assert_eq!(safe_name(".."), NAMELESS);
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let dir = folder("names");
        assert_eq!(free_path(&dir, "cat.png"), dir.join("cat.png"));
        std::fs::write(dir.join("cat.png"), b"x").unwrap();
        assert_eq!(free_path(&dir, "cat.png"), dir.join("cat (2).png"));
        std::fs::write(dir.join("cat (2).png"), b"x").unwrap();
        assert_eq!(free_path(&dir, "cat.png"), dir.join("cat (3).png"));
        std::fs::write(dir.join("notes"), b"x").unwrap();
        assert_eq!(free_path(&dir, "notes"), dir.join("notes (2)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The download endpoint, answering one request with `status` and
    /// `body`.
    fn serving(status: &'static str, body: &'static [u8]) -> String {
        use std::io::Read as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = [0u8; 4096];
            let _ = stream.read(&mut asked);
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });
        base
    }

    #[test]
    fn a_whole_file_lands_under_a_free_name_and_counts_its_bytes() {
        let dir = folder("whole");
        std::fs::write(dir.join("cat.png"), b"old").unwrap();
        let shared = Shared::default();
        let base = serving("200 OK", b"meow!");
        let ended = save(Some(&base), "/f?token=t", &dir, "cat.png", 5, &shared);
        let into = dir.join("cat (2).png");
        assert_eq!(ended, Ok(into.to_string_lossy().into_owned()));
        assert_eq!(std::fs::read(&into).unwrap(), b"meow!");
        assert_eq!(shared.got.load(Ordering::Relaxed), 5);
        assert!(!partial_of(&into).unwrap().exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_short_or_refused_download_leaves_no_file() {
        let dir = folder("short");
        let shared = Shared::default();
        let short = save(
            Some(&serving("200 OK", b"me")),
            "/f?token=t",
            &dir,
            "cat.png",
            5,
            &shared,
        );
        assert_eq!(short, Err(SaveFailure::Unreachable));
        let gone = save(
            Some(&serving("404 Not Found", b"")),
            "/f?token=t",
            &dir,
            "cat.png",
            5,
            &shared,
        );
        assert_eq!(gone, Err(SaveFailure::Unavailable), "its link turned away");
        let offline = save(None, "/f?token=t", &dir, "cat.png", 5, &shared);
        assert_eq!(offline, Err(SaveFailure::Unreachable));
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert!(left.is_empty(), "nothing left behind");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
