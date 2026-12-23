//! Faces (G39; docs/04 §9.7 "Avatar"): the session is the kit's people book
//! (`kizuna_ui_kit::avatar::set_people_book`), so the colour a person chose and their uploaded
//! picture show wherever their avatar is drawn (messages, threads, members, profiles, the
//! account strip and the rail, DMs, pickers, search), from their profile in the people store,
//! by account ID, as the avatar draws; no screen asks for them.
//!
//! - **One source per picture.** [`Session::avatar_picture`] hands out one kit `MediaSource`
//!   per file, kept while anything draws it, read like any file ([`Session::file_reader`]).
//!   The kit's picture cache decodes it at each avatar's own side in device pixels, one entry
//!   per picture and size, off the main thread.
//! - **Read once its link is known.** The source is gated ([`Gate`], the kit's
//!   `MediaSource::once_ready`): until the file's download link is known the avatar shows the
//!   initials and nothing is read. The first draw of a gated picture says it is wanted; the
//!   link book notes the file and wakes the session once, which asks for every file noted
//!   since in one `MediaIntent::ShowFiles` (the engine sends `media.authorize_downloads` in
//!   batches of up to 100, skipping those it has asked for or knows). Never one ask per row or
//!   per frame: a gate asks once, until the connection comes back.
//! - **Shows once it can.** When the link arrives the gate opens (and stays open: a link that
//!   later runs out is asked for again by the reader itself) and every window draws again; a
//!   failed read loads again once a new link comes or the connection is back
//!   (`MediaSource::retry_when` with the file's revival count).
//! - **Colour.** A chosen colour (`picture_colour`, 0 to 15) wins; with none, the slot the
//!   account ID hashes to; yours is the accent's unless you chose one.
//! - **Cheap as it draws.** The book reads what the session holds (the profile, the one source
//!   per file). A person not known yet is drawn as the screen built them, and their profile is
//!   asked for with the others drawn meanwhile (`identity.get_profiles` in batches, once a
//!   connection); your own is asked for once each signed-in connection (your sign-in says only
//!   your names).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use gpui::{App, Entity, WeakEntity};
use kizuna_client_core::backend::media::limits;
use kizuna_client_core::backend::{AttachmentId, PersonId};
use kizuna_ui_kit::avatar::{Known, PeopleBook, set_people_book};
use kizuna_ui_kit::media::{Fetched, MediaSource, Readiness};

use crate::Session;
use crate::pictures::LinkBook;

/// Whether a picture's file can be read yet (its download link has been known), shared by its
/// one source; asks for the link once when drawn before then.
#[derive(Debug)]
pub(crate) struct Gate {
    file: AttachmentId,
    /// Its link has been known: stays so (a link that runs out is the reader's to renew).
    open: AtomicBool,
    /// Its link was asked for (until the connection comes back).
    asked: AtomicBool,
    book: Weak<LinkBook>,
}

impl Gate {
    pub(crate) fn new(file: AttachmentId, open: bool, book: Weak<LinkBook>) -> Self {
        Self {
            file,
            open: AtomicBool::new(open),
            asked: AtomicBool::new(false),
            book,
        }
    }

    /// Its link is known now: whether that opened it.
    pub(crate) fn open(&self) -> bool {
        !self.open.swap(true, Ordering::Relaxed)
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    /// The connection came back: a gate still shut may ask again.
    pub(crate) fn ask_again(&self) {
        if !self.is_open() {
            self.asked.store(false, Ordering::Relaxed);
        }
    }
}

impl Readiness for Gate {
    fn ready(&self) -> bool {
        self.is_open()
    }

    fn want(&self) {
        if !self.asked.swap(true, Ordering::Relaxed)
            && let Some(book) = self.book.upgrade()
        {
            book.want(self.file);
        }
    }
}

impl Session {
    /// File `file` as avatars draw it (a person's uploaded picture): one source per file,
    /// gated on its download link and read again after a failure once it may work; `None`
    /// without a server to read from.
    #[must_use]
    pub fn avatar_picture(&self, file: AttachmentId) -> Option<MediaSource> {
        if let Some(source) = self.links.source(file) {
            return Some(source);
        }
        let reader = self.file_reader(file, limits::PICTURE_SIZE_MAX)?;
        let revival = reader.revival();
        let gate = self.links.gate(file);
        let source = MediaSource::fetch_stoppable(format!("avatar:{file}"), move |stop| {
            reader
                .read(stop)
                .map(Fetched::Encoded)
                .map_err(|why| why.to_string())
        })
        .retry_when(revival)
        .once_ready(Arc::clone(&gate) as Arc<dyn Readiness>);
        self.links.keep_source(file, gate, &source);
        Some(source)
    }
}

/// The session as the kit's people book: what the app holds of a person, by account ID (their
/// profile's colour and picture; whether it is you). Nothing waits here: a person whose profile
/// isn't known yet is drawn as the screen built them, and asked for (batched, once a
/// connection) until it comes.
struct Book(WeakEntity<Session>);

impl PeopleBook for Book {
    fn known(&self, id: &str, cx: &App) -> Option<Known> {
        let id = PersonId::parse(id).ok()?;
        let session = self.0.upgrade()?;
        let session = session.read(cx);
        let you = session.engine.me() == Some(id);
        let profile = session.people().get(id);
        if profile.is_none() && !you {
            // Not known yet (a member row, the header's faces): asked for, with the others
            // drawn meanwhile, once a connection; drawn as built until it comes.
            session.links.want_person(id);
            return None;
        }
        Some(Known {
            you,
            colour: profile.and_then(|p| p.picture_colour),
            picture: profile
                .and_then(|p| p.avatar)
                .and_then(|file| session.avatar_picture(file)),
        })
    }
}

/// The kit's avatars learn people from `session` from now on.
pub(crate) fn lend_book(session: &Entity<Session>, cx: &mut App) {
    set_people_book(Book(session.downgrade()), cx);
}
