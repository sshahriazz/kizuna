//! Faces (G39; docs/04 §9.7 "Avatar"): the session is the kit's people book
//! (`kizuna_ui_kit::avatar::set_people_book`), so the colour a person chose and their uploaded
//! picture show wherever their avatar is drawn (messages, threads, members, profiles, the
//! account strip and the rail, DMs, pickers, search), from their profile in the people store,
//! by account ID, as the avatar draws; no screen asks for them.
//!
//! - **One source per picture.** [`Session::avatar_picture`] hands out one kit `MediaSource`
//!   per file, read like any file ([`Session::file_reader`]). It is kept while someone known has
//!   that picture (dropped when they change it, and on sign-out), the [`KEPT_MAX`] drawn last at
//!   most: not while something draws it, since nothing does between two frames. The kit's
//!   picture cache reads its bytes once and decodes them at each avatar's own side in device
//!   pixels, one entry per picture and size, off the main thread.
//! - **Read once its link is known.** The source is gated ([`Gate`], the kit's
//!   `MediaSource::once_ready`): until the file's download link is known the avatar shows the
//!   initials and nothing is read. Drawing a gated picture says it is wanted; the first time
//!   wakes the session, which asks for every file noted since in one `MediaIntent::ShowFiles`
//!   (the engine sends `media.authorize_downloads` in batches of up to 100, skipping those it
//!   has asked for or knows). Never one ask per row or per frame, and never in a loop while the
//!   server can't answer: a file is asked for again only [`LINK_ASK_AGAIN`] after the last time
//!   (the windows draw again then, so what still shows it wants it again), or once the
//!   connection comes back. A file the person may not read is not asked for again.
//! - **Shows once it can.** When the link arrives the gate opens (and stays open: a link that
//!   later runs out is asked for again by the reader itself) and every window draws again; a
//!   failed read loads again once a new link comes or the connection is back
//!   (`MediaSource::retry_when` with the file's revival count). A profile that changes the
//!   colour or picture of someone drawn draws every window again too ([`Faces::drew`]).
//! - **Colour.** A chosen colour (`picture_colour`, 0 to 15) wins; with none, the slot the
//!   account ID hashes to; yours is the accent's unless you chose one.
//! - **Cheap as it draws.** The book reads what the session holds (the profile, the one source
//!   per file). A person not known yet is drawn as the screen built them, and their profile is
//!   asked for with the others drawn meanwhile (`identity.get_profiles` in batches, once a
//!   connection); your own is asked for once each signed-in connection (your sign-in says only
//!   your names).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use gpui::{App, Context, Entity, WeakEntity};
use kizuna_client_core::backend::media::limits;
use kizuna_client_core::backend::{AttachmentId, PersonId, Profile, Status};
use kizuna_client_core::time::Moment;
use kizuna_client_engine::{IdentityIntent, Intent};
use kizuna_ui_kit::avatar::{Known, PeopleBook, set_people_book};
use kizuna_ui_kit::media::{Fetched, MediaSource, Readiness};

use crate::Session;
use crate::pictures::{LINK_ASK_AGAIN, LinkBook};

/// The most pictures kept for avatars: past it, the one drawn longest ago goes (it is made
/// again if drawn).
const KEPT_MAX: usize = 300;

/// What an avatar draws of a person beyond their name: the colour they chose, their picture.
type Look = (Option<u32>, Option<AttachmentId>);

/// Person `p`'s look.
fn look(p: &Profile) -> Look {
    (p.picture_colour, p.avatar)
}

/// Whether a picture's file can be read yet (its download link has been known), shared by its
/// one source; says it is wanted when drawn before then.
pub(crate) struct Gate {
    file: AttachmentId,
    /// Its link has been known: stays so (a link that runs out is the reader's to renew).
    open: AtomicBool,
    faces: Weak<Faces>,
}

impl Readiness for Gate {
    fn ready(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    fn want(&self) {
        if let Some(faces) = self.faces.upgrade() {
            faces.want(self.file);
        }
    }
}

/// One picture kept for avatars.
struct Picture {
    gate: Arc<Gate>,
    source: MediaSource,
    /// When it was last handed out, in [`Kept::used`]'s count.
    used: u64,
}

/// What [`Faces`] holds.
#[derive(Default)]
struct Kept {
    pictures: BTreeMap<AttachmentId, Picture>,
    used: u64,
    /// Files drawn before their links are known, to ask for.
    wanted: BTreeSet<AttachmentId>,
    /// Those asked for, and when: not again before [`LINK_ASK_AGAIN`].
    asked: BTreeMap<AttachmentId, Moment>,
    /// People drawn whose profiles aren't known, to ask for; and those asked for this
    /// connection.
    people: BTreeSet<PersonId>,
    people_asked: BTreeSet<PersonId>,
    /// Each person drawn, as they were last drawn.
    drawn: BTreeMap<PersonId, Look>,
    /// The connection was up when last looked at.
    online: bool,
}

/// The avatars' pictures and what they wait for.
pub(crate) struct Faces {
    links: Arc<LinkBook>,
    kept: Mutex<Kept>,
}

impl Faces {
    pub(crate) fn new(links: &Arc<LinkBook>) -> Arc<Self> {
        Arc::new(Self {
            links: Arc::clone(links),
            kept: Mutex::default(),
        })
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `file`'s source, if one is kept: drawn now.
    fn source(&self, file: AttachmentId) -> Option<MediaSource> {
        let mut kept = self.kept();
        kept.used = kept.used.saturating_add(1);
        let used = kept.used;
        let picture = kept.pictures.get_mut(&file)?;
        picture.used = used;
        Some(picture.source.clone())
    }

    /// A gate for `file`'s source, open if its link is known.
    fn gate(self: &Arc<Self>, file: AttachmentId) -> Arc<Gate> {
        Arc::new(Gate {
            file,
            open: AtomicBool::new(self.links.link_known(file) == Some(true)),
            faces: Arc::downgrade(self),
        })
    }

    /// Keeps `source` for every avatar of `file`; past [`KEPT_MAX`], the one drawn longest ago
    /// goes.
    fn keep(&self, file: AttachmentId, gate: Arc<Gate>, source: MediaSource) {
        let mut kept = self.kept();
        kept.used = kept.used.saturating_add(1);
        let used = kept.used;
        let picture = Picture { gate, source, used };
        kept.pictures.insert(file, picture);
        if kept.pictures.len() > KEPT_MAX {
            let oldest = kept.pictures.iter().min_by_key(|(_, p)| p.used);
            if let Some(oldest) = oldest.map(|(file, _)| *file) {
                kept.pictures.remove(&oldest);
            }
        }
    }

    /// An avatar of `file` is drawn before its link is known: asked for with the others wanted
    /// meanwhile, once the session wakes, unless it was a moment ago or can't be read.
    fn want(&self, file: AttachmentId) {
        let mut kept = self.kept();
        if !kept.asked.contains_key(&file)
            && self.links.link_known(file) != Some(false)
            && kept.wanted.insert(file)
        {
            self.links.wake();
        }
    }

    /// An avatar of `person` is drawn before their profile is known: asked for with the others
    /// drawn meanwhile, once the session wakes (once a connection).
    fn want_person(&self, person: PersonId) {
        let mut kept = self.kept();
        if kept.people_asked.insert(person) {
            kept.people.insert(person);
            self.links.wake();
        }
    }

    /// An avatar of `person` drew `look` now: a change of it draws the windows again.
    fn drew(&self, person: PersonId, look: Look) {
        self.kept().drawn.insert(person, look);
    }

    /// The link book changed: gates whose links are known open. Whether an avatar can show its
    /// picture now that couldn't.
    pub(crate) fn links_came(&self) -> bool {
        let mut kept = self.kept();
        let mut came = false;
        for (file, picture) in &kept.pictures {
            if !picture.gate.ready() && self.links.link_known(*file) == Some(true) {
                picture.gate.open.store(true, Ordering::Relaxed);
                came = true;
            }
        }
        // Answered: the link is known, or the file isn't the person's to read.
        kept.asked
            .retain(|file, _| self.links.link_known(*file).is_none());
        came
    }

    /// The connection is up (`online`) or not: whether it has just come up.
    pub(crate) fn came_online(&self, online: bool) -> bool {
        let was = std::mem::replace(&mut self.kept().online, online);
        online && !was
    }

    /// The connection came back: files and people asked for without an answer may be asked for
    /// again. Whether any was (what still shows them wants them again as it draws).
    pub(crate) fn ask_again(&self) -> bool {
        let mut kept = self.kept();
        let any = !(kept.asked.is_empty() && kept.people_asked.is_empty());
        kept.asked.clear();
        kept.people_asked.clear();
        if !kept.wanted.is_empty() {
            self.links.wake();
        }
        any
    }

    /// Files asked for [`LINK_ASK_AGAIN`] ago or more without an answer may be asked for again:
    /// whether any was.
    fn due(&self, now: Moment) -> bool {
        let mut kept = self.kept();
        let before = kept.asked.len();
        kept.asked
            .retain(|_, at| now.saturating_duration_since(*at) < LINK_ASK_AGAIN);
        kept.asked.len() < before
    }

    /// The people store changed: pictures nobody known has go. Whether someone drawn looks
    /// different now.
    fn people_changed(&self, session: &Session) -> bool {
        let people = session.people();
        let mut kept = self.kept();
        if session.engine.me().is_none() {
            // Signed out: nothing of the account stays.
            let online = kept.online;
            *kept = Kept {
                online,
                ..Kept::default()
            };
            return false;
        }
        if !kept.pictures.is_empty() {
            let had: BTreeSet<AttachmentId> = people
                .me()
                .into_iter()
                .chain(people.known())
                .filter_map(|p| p.avatar)
                .collect();
            kept.pictures.retain(|file, _| had.contains(file));
        }
        let changed = kept
            .drawn
            .iter()
            .any(|(id, was)| people.get(*id).is_some_and(|p| look(p) != *was));
        if changed {
            // Noted again as they are drawn again.
            kept.drawn.clear();
        }
        changed
    }
}

impl Session {
    /// File `file` as avatars draw it (a person's uploaded picture): one source per file,
    /// gated on its download link and read again after a failure once it may work; `None`
    /// without a server to read from.
    #[must_use]
    pub fn avatar_picture(&self, file: AttachmentId) -> Option<MediaSource> {
        if let Some(source) = self.faces.source(file) {
            return Some(source);
        }
        let reader = self.file_reader(file, limits::PICTURE_SIZE_MAX)?;
        let revival = reader.revival();
        let gate = self.faces.gate(file);
        let source = MediaSource::fetch_stoppable(format!("avatar:{file}"), move |stop| {
            reader
                .read(stop)
                .map(Fetched::Encoded)
                .map_err(|why| why.to_string())
        })
        .retry_when(revival)
        .once_ready(Arc::clone(&gate) as Arc<dyn Readiness>);
        self.faces.keep(file, gate, source.clone());
        Some(source)
    }

    /// How many pictures are kept for avatars.
    #[cfg(test)]
    pub(crate) fn faces_kept(&self) -> usize {
        self.faces.kept().pictures.len()
    }

    /// The people store (or who is signed in) changed: every window draws again if someone
    /// drawn looks different now.
    pub(crate) fn people_changed(&self, cx: &mut Context<Self>) {
        if self.faces.people_changed(self) {
            cx.refresh_windows();
        }
    }

    /// Asks for the profiles of people drawn before they were known.
    pub(crate) fn ask_for_people(&mut self, cx: &mut Context<Self>) {
        let people: Vec<PersonId> = std::mem::take(&mut self.faces.kept().people)
            .into_iter()
            .collect();
        if !people.is_empty() {
            let again = false;
            let intent = IdentityIntent::FetchProfiles { people, again };
            self.handle(Intent::Identity(intent), cx);
        }
    }

    /// The files avatars want links for, to ask for now (none while the connection is down: they
    /// wait for it). Once they are due again the windows draw again, if no answer came.
    pub(crate) fn take_faces_wanted(&self, cx: &mut Context<Self>) -> BTreeSet<AttachmentId> {
        if !matches!(self.engine.status(), Status::Connected { .. }) {
            return BTreeSet::new();
        }
        let now = self.now(cx);
        let mut kept = self.faces.kept();
        let wanted = std::mem::take(&mut kept.wanted);
        kept.asked.extend(wanted.iter().map(|file| (*file, now)));
        if !wanted.is_empty() {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LINK_ASK_AGAIN).await;
                let _ = this.update(cx, |s, cx| {
                    if s.faces.due(s.now(cx)) {
                        cx.refresh_windows();
                    }
                });
            })
            .detach();
        }
        wanted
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
        let (colour, file) = profile.map(look).unwrap_or_default();
        session.faces.drew(id, (colour, file));
        if profile.is_none() && !you {
            // Not known yet (a member row, the header's faces): asked for, with the others
            // drawn meanwhile, once a connection; drawn as built until it comes.
            session.faces.want_person(id);
        }
        let picture = file.and_then(|file| session.avatar_picture(file));
        // Nothing to add: drawn as built, without a copy.
        (you || colour.is_some() || picture.is_some()).then_some(Known {
            you,
            colour,
            picture,
        })
    }
}

/// The kit's avatars learn people from `session` from now on.
pub(crate) fn lend_book(session: &Entity<Session>, cx: &mut App) {
    set_people_book(Book(session.downgrade()), cx);
}
