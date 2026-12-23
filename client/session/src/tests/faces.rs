//! Faces (G39): the session is the kit's people book. A list of 50 rows by 10 people (built
//! from ids and names alone, as every screen builds them) shares one picture source per
//! person, reads nothing and shows initials before the links are known, asks for all ten links
//! in one `media.authorize_downloads`, never again however often the rows are drawn, and shows
//! every picture once the links come, without the rows being built again. The kit's side (at
//! most one read and one decode per person per size) is `client/ui-kit/tests/media_gated.rs`.

use std::collections::{BTreeSet, HashSet};

use kizuna_client_core::backend::media::{DownloadLink, DownloadLinks};
use kizuna_client_core::backend::{
    IdentityCommand, MediaCommand, MediaReply, Reply as BackendReply,
};
use kizuna_ui_kit::avatar::{Hue, Person, dressed};
use kizuna_ui_kit::media::MediaSource;

use super::*;

/// The mock, recording each `media.authorize_downloads` it is sent and answering it with a
/// link for every file (the mock knows none of them), and each `identity.get_profiles`, with
/// events a test slips in.
struct Asking {
    mock: MockBackend,
    asks: Shared<(CommandId, Vec<AttachmentId>)>,
    profiles: Shared<Vec<PersonId>>,
    inject: Shared<Event>,
}

impl Asking {
    fn new() -> Self {
        Self {
            mock: MockBackend::connected(),
            asks: Shared::default(),
            profiles: Shared::default(),
            inject: Shared::default(),
        }
    }
}

impl Backend for Asking {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        let files = match &command {
            Command::Media(MediaCommand::AuthorizeDownloads { files }) => Some(files.clone()),
            Command::Identity(IdentityCommand::FetchProfiles { ids }) => {
                self.profiles.borrow_mut().push(ids.clone());
                None
            }
            _ => None,
        };
        let id = self.mock.send(command, now);
        if let Some(files) = files {
            self.asks.borrow_mut().push((id, files));
        }
        id
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.mock.resend(id, command, now);
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        let asks = self.asks.borrow();
        let mut events = std::mem::take(&mut *self.inject.borrow_mut());
        events.extend(self.mock.poll(now));
        events
            .into_iter()
            .map(|event| match event {
                Event::Reply(id, _) if asks.iter().any(|(a, _)| *a == id) => {
                    let files = asks.iter().find(|(a, _)| *a == id).map(|(_, f)| f);
                    let links = files
                        .into_iter()
                        .flatten()
                        .map(|file| DownloadLink {
                            file: *file,
                            path: format!("/v1/media/files/{file}?token=t"),
                            expires_at_ms: 1,
                        })
                        .collect();
                    let links = DownloadLinks {
                        links,
                        refused: Vec::new(),
                    };
                    Event::Reply(
                        id,
                        Ok(BackendReply::Media(MediaReply::DownloadLinks(links))),
                    )
                }
                event => event,
            })
            .collect()
    }

    fn next_wake(&self) -> Option<Moment> {
        self.mock.next_wake()
    }

    fn status(&self) -> Status {
        self.mock.status()
    }
}

/// Person `n` of ten: their id, and their profile with their own picture (number 3 chose
/// colour 12).
fn person(n: u128) -> (PersonId, Profile) {
    let id = PersonId::from_u128(0x100 + n);
    let mut profile = Profile::new(id, format!("p{n}"), format!("Person {n}"));
    profile.avatar = Some(AttachmentId::from_u128(0x1000 + n));
    profile.picture_colour = (n == 3).then_some(12);
    (id, profile)
}

/// Row `row`'s author, as a screen builds them: the id and name it has.
fn author(row: usize) -> Person {
    let (id, profile) = person((row % 10) as u128);
    Person::new(&id.to_string(), profile.display_name)
}

/// `rows` as their avatars draw them now.
fn drawn(rows: &[Person], cx: &mut TestAppContext) -> Vec<Person> {
    cx.update(|cx| {
        rows.iter()
            .map(|p| dressed(p, cx).unwrap_or_else(|| p.clone()))
            .collect()
    })
}

/// How many of `rows` can draw their picture now (each one asked is drawn once).
fn drawable(rows: &[Person]) -> usize {
    rows.iter()
        .filter(|p| p.picture_source().is_some_and(MediaSource::ready))
        .count()
}

/// A session signed in to "a server" on `backend` (reads would go to a closed port).
fn on_server(backend: Asking, cx: &mut TestAppContext) -> Entity<Session> {
    let host = Host {
        base_url: Some("http://127.0.0.1:9".into()),
        ..Host::default()
    };
    live_on(Box::new(backend), Some(ada()), host, cx)
}

#[gpui::test]
fn fifty_rows_by_ten_people_ask_for_their_pictures_once_in_one_batch(cx: &mut TestAppContext) {
    let backend = Asking::new();
    let (asks, inject) = (backend.asks.clone(), backend.inject.clone());
    let session = on_server(backend, cx);
    settle(cx);
    inject
        .borrow_mut()
        .extend((0..10).map(|n| Event::Pushed(Push::ProfileUpdated(person(n).1))));
    poll(&session, cx);
    asks.borrow_mut().clear();
    let rows: Vec<Person> = (0..50).map(author).collect();
    // Fifty rows, ten pictures: one source each, shared.
    let shown = drawn(&rows, cx);
    let keys: HashSet<_> = shown
        .iter()
        .filter_map(|p| p.picture_source().map(|s| s.key().clone()))
        .collect();
    assert_eq!(keys.len(), 10, "one source per person: {keys:?}");
    // The colour chosen wins; the others keep their account's hue.
    assert_eq!(shown[3].hue(), Hue::Slot(12));
    assert_eq!(shown[4].hue(), Hue::of(rows[4].id()));
    // Drawn before their links are known: initials, and nothing asked yet (it waits for the
    // session to wake), however often they are drawn.
    for _ in 0..3 {
        assert_eq!(drawable(&drawn(&rows, cx)), 0);
    }
    assert!(asks.borrow().is_empty(), "nothing asked while drawing");
    settle(cx);
    let asked = asks.borrow().clone();
    assert_eq!(asked.len(), 1, "one batched ask: {asked:?}");
    let files: BTreeSet<AttachmentId> = asked[0].1.iter().copied().collect();
    let want: BTreeSet<AttachmentId> = (0..10).filter_map(|n| person(n).1.avatar).collect();
    assert_eq!(files, want, "all ten files, each once");
    // The links came: every row's picture can be read now, without building the rows again,
    // and drawing them asks nothing more.
    assert_eq!(drawable(&drawn(&rows, cx)), 50);
    settle(cx);
    assert_eq!(asks.borrow().len(), 1, "never asked again");
    // You, built as anyone: your own hue. Someone not known: as built.
    let mine = drawn(&[Person::new(ME, "Ada")], cx);
    assert_eq!(mine[0].hue(), Hue::You);
    let stranger = Person::new(&PersonId::from_u128(9).to_string(), "Stranger");
    assert!(drawn(&[stranger], cx)[0].picture_source().is_none());
}

#[gpui::test]
fn without_a_server_a_face_is_its_initials_in_its_colour(cx: &mut TestAppContext) {
    let backend = Asking::new();
    let inject = backend.inject.clone();
    let session = live_on(Box::new(backend), Some(ada()), Host::default(), cx);
    settle(cx);
    inject
        .borrow_mut()
        .push(Event::Pushed(Push::ProfileUpdated(person(3).1)));
    poll(&session, cx);
    let face = &drawn(&[author(3)], cx)[0];
    assert!(face.picture_source().is_none(), "nothing to read from");
    assert_eq!(face.hue(), Hue::Slot(12));
}

/// People drawn before their profiles are known (a member row, the header's faces): drawn as
/// built, their profiles asked for in one `identity.get_profiles` however often they are
/// drawn, and dressed once the profiles come.
#[gpui::test]
fn people_not_known_yet_are_asked_for_once_together(cx: &mut TestAppContext) {
    let backend = Asking::new();
    let (profiles, inject) = (backend.profiles.clone(), backend.inject.clone());
    let session = on_server(backend, cx);
    settle(cx);
    profiles.borrow_mut().clear();
    let rows: Vec<Person> = (0..20).map(author).collect();
    for _ in 0..3 {
        let shown = drawn(&rows, cx);
        assert!(shown.iter().all(|p| p.picture_source().is_none()));
    }
    settle(cx);
    drawn(&rows, cx);
    settle(cx);
    let asked = profiles.borrow().clone();
    assert_eq!(asked.len(), 1, "one batched ask: {asked:?}");
    let ids: BTreeSet<PersonId> = asked[0].iter().copied().collect();
    let want: BTreeSet<PersonId> = (0..10).map(|n| person(n).0).collect();
    assert_eq!(ids, want, "all ten people, each once");
    // Their profiles come: the same rows, drawn again, carry their colours and pictures.
    inject
        .borrow_mut()
        .extend((0..10).map(|n| Event::Pushed(Push::ProfileUpdated(person(n).1))));
    poll(&session, cx);
    let shown = drawn(&rows, cx);
    assert_eq!(shown[3].hue(), Hue::Slot(12));
    assert!(shown.iter().all(|p| p.picture_source().is_some()));
}
