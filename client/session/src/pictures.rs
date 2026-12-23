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
//!   does it waits at most [`LINK_WAIT`]. It reads at most the bytes it
//!   was given: what a preview may be, or an original the view chose to
//!   show whole. A reader whose picture left view stops (its stop flag,
//!   set by the kit's picture cache): it stops waiting, and its download
//!   breaks off.
//! - **Links run out.** Each link in the book carries when it stops being
//!   used; past that it counts as missing. A reader that finds its link
//!   missing or run out says so in the book and wakes the session, which
//!   asks for the link again (`MediaIntent::ShowFiles`); the reader waits
//!   for the new one.
//! - **Turned away once, tried again.** A link the server turns away
//!   (out of date) is reported to the engine (`MediaIntent::DownloadFailed`,
//!   which asks for it once more) and the reader waits for the new link
//!   and reads again, once. Turned away again, it fails as such
//!   ([`ReadFailure::TurnedAway`]), and the view offers "Try again".
//! - **A failure isn't for ever.** A read that failed is noted in the
//!   book. When a new link for that file arrives, or the connection comes
//!   back, the file's revival count ([`FileReader::revival`]) moves on and
//!   every window draws again: a picture drawn with the kit's
//!   `MediaSource::retry_when` loads again then (an attachment, your
//!   avatar, a workspace icon), so a picture opened offline or on a slow
//!   reconnect shows once it can, without a restart.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use gpui::Context;
use kizuna_client_core::backend::media::MediaErrorCode;
use kizuna_client_core::backend::{AttachmentId, Notify, PersonId, Status};
use kizuna_client_core::time::Moment;
use kizuna_client_engine::{IdentityIntent, Intent, MediaIntent};
use kizuna_client_store::Downloads;

use kizuna_ui_kit::media::MediaSource;

use crate::Session;
use crate::faces::Gate;
pub use crate::read_failure::ReadFailure;

/// The longest a reader waits for its file's link.
pub const LINK_WAIT: Duration = Duration::from_secs(5);

/// The least time between two asks for one picture's link while none comes (a view asking
/// again: never in a loop while the server can't answer), unless the connection came back.
pub const LINK_ASK_AGAIN: Duration = Duration::from_secs(30);
/// How often a waiting reader looks at its stop flag.
const STOP_LOOK: Duration = Duration::from_millis(100);

/// What a reader knows of a file's link.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// The download endpoint's path with its token, used until `until`.
    Link { path: String, until: Instant },
    /// The person may not read it.
    Refused,
}

/// What a reader needs the session to ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// A link: none known, or it ran out.
    Link,
    /// A new link: this one was turned away.
    TurnedAway,
}

/// The book's contents.
#[derive(Debug, Default)]
struct Pages {
    links: BTreeMap<AttachmentId, Entry>,
    needs: BTreeMap<AttachmentId, Need>,
    /// Files whose last read failed: revived when a new link comes, or the
    /// connection comes back.
    failed: BTreeSet<AttachmentId>,
    /// Each file's revival count, while a picture is drawn with it.
    revivals: BTreeMap<AttachmentId, Arc<AtomicU64>>,
    /// The avatars' pictures (`crate::faces`): each file's one source and its gate, while
    /// anything draws it.
    faces: BTreeMap<AttachmentId, (Arc<Gate>, MediaSource)>,
    /// People an avatar drew whose profile isn't known: to ask for (`crate::faces`), and
    /// those asked for this connection.
    people: BTreeSet<PersonId>,
    people_asked: BTreeSet<PersonId>,
}

/// The download links, shared with the readers off the UI thread.
#[derive(Default)]
pub(crate) struct LinkBook {
    pages: Mutex<Pages>,
    changed: Condvar,
    /// Wakes the session when a reader needs something asked for.
    wake: Arc<Notify>,
}

// The links carry tokens: never shown.
impl std::fmt::Debug for LinkBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkBook(..)")
    }
}

impl LinkBook {
    /// The book as `downloads` stands at `now` (the session's clock; the
    /// links' ends turned into this computer's `Instant`s); waiting
    /// readers look again. Whether a file whose read failed was revived.
    pub(crate) fn refresh(&self, downloads: &Downloads, now: Moment) -> bool {
        let here = Instant::now();
        let mut next: BTreeMap<AttachmentId, Entry> = downloads
            .good_until(now)
            .map(|(file, path, until)| {
                let until = here + until.saturating_duration_since(now);
                (
                    file,
                    Entry::Link {
                        path: path.to_owned(),
                        until,
                    },
                )
            })
            .collect();
        next.extend(downloads.refused_files().map(|f| (f, Entry::Refused)));
        self.replace(next)
    }

    /// The book holds `next`; waiting readers look again. A file whose read
    /// failed and that has a new link now is revived: whether any was.
    fn replace(&self, next: BTreeMap<AttachmentId, Entry>) -> bool {
        let revived = self.pages.lock().is_ok_and(|mut pages| {
            let Pages {
                links,
                failed,
                revivals,
                faces,
                ..
            } = &mut *pages;
            // A source nothing draws any more goes (its gate is held by it and here alone).
            faces.retain(|_, (gate, _)| Arc::strong_count(gate) > 2);
            // A count no picture holds any more goes, and the failure with it.
            revivals.retain(|_, count| Arc::strong_count(count) > 1);
            failed.retain(|file| revivals.contains_key(file));
            let fresh: Vec<AttachmentId> = failed
                .iter()
                .copied()
                .filter(|file| {
                    matches!(next.get(file), Some(Entry::Link { .. }))
                        && next.get(file) != links.get(file)
                })
                .collect();
            *links = next;
            for file in &fresh {
                failed.remove(file);
                if let Some(count) = revivals.get(file) {
                    count.fetch_add(1, Ordering::Relaxed);
                }
            }
            // An avatar whose link came can be read now: drawn again.
            let mut opened = false;
            for (file, (gate, _)) in faces.iter() {
                opened |= matches!(links.get(file), Some(Entry::Link { .. })) && gate.open();
            }
            !fresh.is_empty() || opened
        });
        self.changed.notify_all();
        revived
    }

    /// The connection came back: every file whose read failed is revived.
    /// Whether any was.
    fn revive_all(&self) -> bool {
        self.pages.lock().is_ok_and(|mut pages| {
            let Pages {
                failed,
                revivals,
                faces,
                people_asked,
                ..
            } = &mut *pages;
            // An avatar whose link never came may ask for it again, and so may a person not
            // known yet.
            for (gate, _) in faces.values() {
                gate.ask_again();
            }
            people_asked.clear();
            let mut any = false;
            for count in failed.iter().filter_map(|file| revivals.get(file)) {
                count.fetch_add(1, Ordering::Relaxed);
                any = true;
            }
            failed.clear();
            any
        })
    }

    /// `file`'s revival count (made on first ask).
    fn revival(&self, file: AttachmentId) -> Arc<AtomicU64> {
        self.pages.lock().map_or_else(
            |_| Arc::default(),
            |mut pages| Arc::clone(pages.revivals.entry(file).or_default()),
        )
    }

    /// `file`'s avatar source, if one is drawn.
    pub(crate) fn source(&self, file: AttachmentId) -> Option<MediaSource> {
        let pages = self.pages.lock().ok()?;
        pages.faces.get(&file).map(|(_, source)| source.clone())
    }

    /// A gate for `file`'s avatar source, open if its link is known.
    pub(crate) fn gate(self: &Arc<Self>, file: AttachmentId) -> Arc<Gate> {
        let open = self
            .pages
            .lock()
            .is_ok_and(|pages| matches!(pages.links.get(&file), Some(Entry::Link { .. })));
        Arc::new(Gate::new(file, open, Arc::downgrade(self)))
    }

    /// Keeps `source`, `file`'s avatar source (gated by `gate`), for every avatar of it.
    pub(crate) fn keep_source(&self, file: AttachmentId, gate: Arc<Gate>, source: &MediaSource) {
        if let Ok(mut pages) = self.pages.lock() {
            pages.faces.insert(file, (gate, source.clone()));
        }
    }

    /// An avatar of `file` is drawn before its link is known: asked for, with the others
    /// wanted meanwhile, once the session wakes.
    pub(crate) fn want(&self, file: AttachmentId) {
        if let Ok(mut pages) = self.pages.lock() {
            self.need(&mut pages, file, Need::Link);
        }
    }

    /// An avatar of `person` is drawn before their profile is known: asked for, with the
    /// others drawn meanwhile, once the session wakes (once a connection).
    pub(crate) fn want_person(&self, person: PersonId) {
        if let Ok(mut pages) = self.pages.lock()
            && pages.people_asked.insert(person)
        {
            pages.people.insert(person);
            self.wake.notify_one();
        }
    }

    /// The people to ask for, taken.
    fn take_people(&self) -> Vec<PersonId> {
        self.pages
            .lock()
            .map(|mut p| std::mem::take(&mut p.people).into_iter().collect())
            .unwrap_or_default()
    }

    /// A read of `file` failed.
    fn failed(&self, file: AttachmentId) {
        if let Ok(mut pages) = self.pages.lock() {
            pages.failed.insert(file);
        }
    }

    /// What readers need asked for, taken.
    pub(crate) fn take_needs(&self) -> BTreeMap<AttachmentId, Need> {
        self.pages
            .lock()
            .map(|mut p| std::mem::take(&mut p.needs))
            .unwrap_or_default()
    }

    /// Says a reader needs `need` for `file`, and wakes the session.
    fn need(&self, pages: &mut Pages, file: AttachmentId, need: Need) {
        let had = pages.needs.insert(file, need);
        // A turned-away link is never downgraded to a plain ask.
        if had == Some(Need::TurnedAway) {
            pages.needs.insert(file, Need::TurnedAway);
        }
        self.wake.notify_one();
    }

    /// `file`'s link (other than `not`, one turned away), waiting until
    /// `deadline` for one, or until `stop` is set.
    fn wait(
        &self,
        file: AttachmentId,
        not: Option<&str>,
        deadline: Instant,
        stop: &AtomicBool,
    ) -> Result<String, ReadFailure> {
        let Ok(mut pages) = self.pages.lock() else {
            return Err(ReadFailure::Unreachable);
        };
        // Asked for once per wait: the session's ask stands until answered.
        let mut asked = false;
        loop {
            let now = Instant::now();
            match pages.links.get(&file) {
                Some(Entry::Link { path, until }) if *until > now && Some(path.as_str()) != not => {
                    return Ok(path.clone());
                }
                Some(Entry::Refused) => return Err(ReadFailure::Refused),
                _ if !asked => {
                    asked = true;
                    let need = if not.is_some() {
                        Need::TurnedAway
                    } else {
                        Need::Link
                    };
                    self.need(&mut pages, file, need);
                }
                _ => {}
            }
            let left = deadline.saturating_duration_since(now);
            if left.is_zero() || stop.load(Ordering::Relaxed) {
                return Err(ReadFailure::Unreachable);
            }
            pages = match self.changed.wait_timeout(pages, left.min(STOP_LOOK)) {
                Ok((pages, _)) => pages,
                Err(_) => return Err(ReadFailure::Unreachable),
            };
        }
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
    /// link is known (waiting up to [`LINK_WAIT`]), read with it; a link
    /// turned away is asked for again and the read tried once more. `stop`
    /// set (the picture left view): it stops waiting, and breaks off.
    ///
    /// # Errors
    /// Why not ([`ReadFailure`]).
    pub fn read(&self, stop: &AtomicBool) -> Result<Vec<u8>, ReadFailure> {
        let read = self.try_read(stop);
        // Stopped, it left view: nothing to revive.
        if read.is_err() && !stop.load(Ordering::Relaxed) {
            self.book.failed(self.file);
        }
        read
    }

    /// The count that moves on when a failed read of this file may work
    /// now (a new link, the connection back): give it to the kit's
    /// `MediaSource::retry_when`, and the picture loads again then.
    #[must_use]
    pub fn revival(&self) -> Arc<AtomicU64> {
        self.book.revival(self.file)
    }

    fn try_read(&self, stop: &AtomicBool) -> Result<Vec<u8>, ReadFailure> {
        let path = self
            .book
            .wait(self.file, None, Instant::now() + LINK_WAIT, stop)?;
        match self.read_with(&path, stop) {
            Err(ReadFailure::TurnedAway) => {
                let again =
                    self.book
                        .wait(self.file, Some(&path), Instant::now() + LINK_WAIT, stop)?;
                self.read_with(&again, stop)
            }
            done => done,
        }
    }

    /// The file's bytes read with `path`.
    fn read_with(&self, path: &str, stop: &AtomicBool) -> Result<Vec<u8>, ReadFailure> {
        let mut bytes = Vec::new();
        kizuna_client_host_native::media::download(&self.base, path, &mut bytes, self.max, stop)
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

    /// The link book mirrors the download links store at `now`; a failed
    /// read with a new link is revived, and every window draws again.
    pub(crate) fn refresh_links(&self, now: Moment, cx: &mut Context<Self>) {
        if self.links.refresh(self.engine.downloads(), now) {
            cx.refresh_windows();
        }
    }

    /// The connection changed: back, every failed read is revived, and
    /// every window draws again.
    pub(crate) fn revive_reads(&self, cx: &mut Context<Self>) {
        if matches!(self.engine.status(), Status::Connected { .. }) && self.links.revive_all() {
            cx.refresh_windows();
        }
    }

    /// Asks for what the readers need whenever one wakes the session: a
    /// link turned away is reported (asked for once more), and every link
    /// needed is asked for. Waits without cost while none does.
    pub(crate) fn serve_readers(&mut self, cx: &mut Context<Self>) {
        let wake = Arc::clone(&self.links.wake);
        self.readers = Some(cx.spawn(async move |this, cx| {
            loop {
                wake.notified().await;
                if this.update(cx, |s, cx| s.ask_for_readers(cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Hands the engine what the readers (and the avatars) need now.
    pub(crate) fn ask_for_readers(&mut self, cx: &mut Context<Self>) {
        let people = self.links.take_people();
        if !people.is_empty() {
            let again = false;
            self.handle(
                Intent::Identity(IdentityIntent::FetchProfiles { people, again }),
                cx,
            );
        }
        let needs = self.links.take_needs();
        if needs.is_empty() {
            return;
        }
        for (file, need) in &needs {
            if *need == Need::TurnedAway {
                self.handle(
                    Intent::Media(MediaIntent::DownloadFailed { file: *file }),
                    cx,
                );
            }
        }
        let files = needs.into_keys().collect();
        self.handle(Intent::Media(MediaIntent::ShowFiles { files }), cx);
    }
}

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;
