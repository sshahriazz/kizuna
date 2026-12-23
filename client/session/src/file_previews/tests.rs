//! The session's previews, against a server that counts: a file is fetched once and opens only
//! where the person still is, once no key is held there; asked again it stops, another replaces
//! it, its screen left or its window closed lets it go, its card gone doesn't; at most two run. What is kept goes with the person's session.

use gpui::{
    Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div,
};
use kizuna_client_core::backend::MockBackend;
use kizuna_client_core::sign_in::Principal;
use kizuna_client_core::vault::{StoredSession, Vault};
use kizuna_client_engine::Mode;

use super::fetch::tests::{Files, serve};
use super::*;
use crate::pictures::stream::reader_serving;
use crate::save_file::tests::folder;
use crate::{Host, start};

const CAT: AttachmentId = AttachmentId::from_u128(11);
const DOG: AttachmentId = AttachmentId::from_u128(12);
const OWL: AttachmentId = AttachmentId::from_u128(13);

/// The screen the cards are on.
const SCREEN: u64 = 7;

/// Two cards' Previews, by their focus; one gone is not drawn, and its focus not kept.
struct Cards(Vec<FocusHandle>);

impl Render for Cards {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let cards = self.0.iter().map(|f| div().size_4().track_focus(f));
        div().size_full().children(cards.collect::<Vec<_>>())
    }
}

pub(crate) fn person(name: &str, id: u8) -> StoredSession {
    StoredSession {
        token: format!("t-{name}"),
        session_id: "s".into(),
        device_id: "d".into(),
        principal: Principal {
            id: format!("00000000-0000-7000-8000-0000000000{id:02x}"),
            username: name.into(),
            username_confirmed: true,
            display_name: name.into(),
        },
    }
}

/// A vault that keeps nothing.
pub(crate) struct Refusing;

impl Vault for Refusing {
    fn load(&self, _: &str) -> Result<Option<StoredSession>, String> {
        Ok(None)
    }

    fn save(&self, _: &str, _: &StoredSession) -> Result<(), String> {
        Err("locked".into())
    }

    fn delete(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn device(&self, _: &str) -> Option<String> {
        None
    }

    fn set_device(&self, _: &str, _: &str) {}
}

struct World<'a> {
    session: Entity<Session>,
    cards: Entity<Cards>,
    cache: Cache,
    files: Files,
    cx: &'a mut VisualTestContext,
}

pub(crate) fn live(
    host: Host,
    account: Option<StoredSession>,
    cx: &mut TestAppContext,
) -> Entity<Session> {
    cx.update(|cx| {
        let backend = Box::new(MockBackend::connected());
        start(backend, Mode::Live { account }, host, cx)
    })
}

/// Ada signed in, two cards in a window (the first focused), files from a server that answers
/// "meow!", held back until released if `held`.
fn world<'a>(name: &str, held: bool, cx: &'a mut TestAppContext) -> World<'a> {
    let files = serve("200 OK", b"meow!", held);
    let host = Host {
        base_url: Some(files.base.clone()),
        ..Host::default()
    };
    let session = live(host, Some(person("ada", 0xad)), cx);
    let cache = Cache::new(folder(&format!("previews-{name}")), Budget::APP);
    read_from(&session, &files, &cache, cx);
    let (cards, cx) = cx.add_window_view(|window, cx| {
        let cards = vec![cx.focus_handle(), cx.focus_handle()];
        window.focus(&cards[0], cx);
        Cards(cards)
    });
    // In front: a preview opens nowhere else.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    World {
        session,
        cards,
        cache,
        files,
        cx,
    }
}

fn read_from(session: &Entity<Session>, files: &Files, cache: &Cache, cx: &mut TestAppContext) {
    let base = files.base.clone();
    session.update(cx, |s, cx| {
        s.set_preview_cache(cache.clone(), cx);
        s.previews.reader = Some(std::rc::Rc::new(move |f: &PreviewFile| {
            let max = f.size_bytes;
            Some(reader_serving(f.file, base.clone(), "/f?token=t", max))
        }));
    });
}

fn file(file: AttachmentId, name: &str) -> PreviewFile {
    PreviewFile {
        file,
        name: name.into(),
        filename: name.into(),
        size_bytes: 5,
        screen: SCREEN.into(),
    }
}

impl World<'_> {
    /// Previews `file` from card `at` (focused, as pressing its Preview does).
    fn preview(&mut self, file: PreviewFile, at: usize) {
        let target = self.target(at);
        self.session
            .update(self.cx, |s, cx| s.preview(file, target, cx));
        self.cx.run_until_parked();
    }

    fn target(&mut self, at: usize) -> PreviewTarget {
        self.focus(at);
        let cards = &self.cards;
        self.cx
            .update(|window, cx| PreviewTarget::new(window, &cards.read(cx).0[at]))
    }

    fn focus(&mut self, at: usize) {
        let focus = self.cards.read_with(self.cx, |c, _| c.0[at].clone());
        self.cx.update(|window, cx| window.focus(&focus, cx));
        self.cx.run_until_parked();
    }

    /// The file last handed to the system's previewer.
    fn opened(&mut self) -> Option<PathBuf> {
        self.cx.previewed_file().map(|(path, _)| path)
    }

    fn step(&self, file: AttachmentId) -> Option<PreviewStep> {
        self.session
            .read_with(self.cx, |s, _| s.file_saves().preview(file))
    }

    fn said(&self) -> Option<String> {
        self.session
            .read_with(self.cx, |s, _| s.announcement().map(|a| a.text.to_string()))
    }

    /// Lets fetches land: real threads, the session's timers on the test clock.
    fn until(&mut self, done: impl Fn(&mut Self) -> bool) {
        for _ in 0..400 {
            self.cx.executor().advance_clock(LOOK_EVERY);
            self.cx.run_until_parked();
            if done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("never settled");
    }

    /// Time for a fetch to be looked in on a few times.
    fn looks(&mut self) {
        for _ in 0..8 {
            self.cx.executor().advance_clock(LOOK_EVERY);
            self.cx.run_until_parked();
        }
    }

    /// Every fetch's thread has ended, and was heard.
    fn settle(&mut self) {
        self.until(|w| {
            w.session
                .read_with(w.cx, |s, _| s.previews.threads.load(Ordering::Relaxed) == 0)
        });
        self.cx.executor().advance_clock(LOOK_EVERY);
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn a_file_is_fetched_once_then_opens_from_the_cache(cx: &mut TestAppContext) {
    let mut w = world("once", false, cx);
    let cat = file(CAT, "cat.png");
    let path = w.cache.path(CAT, "cat.png");
    w.preview(cat.clone(), 0);
    assert_eq!(w.step(CAT), Some(PreviewStep::Coming { got: 0 }));
    w.until(|w| w.opened().is_some());
    assert_eq!(w.opened(), Some(path.clone()));
    assert_eq!(w.step(CAT), None, "here: the card is at rest");
    assert_eq!(w.files.asked(), 1);

    w.preview(file(DOG, "dog.png"), 1);
    w.until(|w| w.opened() != Some(path.clone()));
    w.preview(cat, 0);
    assert_eq!(w.opened(), Some(path), "at once");
    assert_eq!(w.files.asked(), 2, "the second preview asked nothing");
    w.cache.clear();
}

#[gpui::test]
fn it_opens_only_where_the_person_still_is(cx: &mut TestAppContext) {
    let mut w = world("moved-on", true, cx);
    w.preview(file(CAT, "cat.png"), 0);
    // On to something else while it comes.
    w.focus(1);
    w.files.release();
    w.settle();
    assert_eq!(w.opened(), None, "nothing takes the keyboard");
    assert_eq!(w.step(CAT), None, "the card is at rest");
    assert_eq!(w.said().as_deref(), Some("cat.png is ready to preview."));
    w.preview(file(CAT, "cat.png"), 0);
    assert!(w.opened().is_some(), "asked for again, it opens at once");
    assert_eq!(w.files.asked(), 1);

    // Another app in front: the same.
    let target = w.target(1);
    w.cx.deactivate_window();
    w.session
        .update(w.cx, |s, cx| s.preview(file(DOG, "dog.png"), target, cx));
    w.settle();
    assert_eq!(w.opened(), Some(w.cache.path(CAT, "cat.png")));
    assert_eq!(w.said().as_deref(), Some("dog.png is ready to preview."));
    w.cache.clear();
}

#[gpui::test]
fn asked_again_while_it_comes_it_stops(cx: &mut TestAppContext) {
    let mut w = world("stop", true, cx);
    w.preview(file(CAT, "cat.png"), 0);
    w.until(|w| w.files.asked() == 1);
    w.preview(file(CAT, "cat.png"), 0);
    assert_eq!(w.step(CAT), None);
    w.settle();
    w.files.release();
    assert_eq!(w.opened(), None);
    assert_eq!(w.cache.hit(CAT, "cat.png", 5), None, "it broke off");
    assert!(!w.cache.path(CAT, "cat.png").parent().unwrap().exists());
    w.cache.clear();
}

#[gpui::test]
fn a_newer_request_replaces_the_older_one(cx: &mut TestAppContext) {
    let mut w = world("replace", true, cx);
    w.preview(file(CAT, "cat.png"), 0);
    w.until(|w| w.files.asked() == 1);
    w.preview(file(DOG, "dog.png"), 1);
    assert_eq!(w.step(CAT), None, "nobody waits for it");
    assert!(matches!(w.step(DOG), Some(PreviewStep::Coming { .. })));
    // Back on the older one's card: it has nothing to open there.
    w.focus(0);
    w.focus(1);
    w.files.release();
    w.until(|w| w.opened().is_some());
    w.settle();
    assert_eq!(w.opened(), Some(w.cache.path(DOG, "dog.png")));
    w.cache.clear();
}

#[gpui::test]
fn two_kept_files_asked_for_in_a_row_open_the_last(cx: &mut TestAppContext) {
    let mut w = world("in-a-row", false, cx);
    for (f, name) in [(CAT, "cat.png"), (DOG, "dog.png")] {
        w.preview(file(f, name), 0);
        w.settle();
    }
    w.preview(file(CAT, "cat.png"), 0);
    let target = w.target(0);
    // The older's opening is still to run as the newer is asked for.
    w.session.update(w.cx, |s, cx| {
        s.preview(file(CAT, "cat.png"), target.clone(), cx);
        s.preview(file(DOG, "dog.png"), target, cx);
    });
    w.cx.run_until_parked();
    assert_eq!(w.opened(), Some(w.cache.path(DOG, "dog.png")));
    w.cache.clear();
}

/// Its card scrolled away: the fetch goes on, and the person hears that it is ready.
#[gpui::test]
fn a_fetch_whose_card_has_gone_goes_on(cx: &mut TestAppContext) {
    let mut w = world("gone", true, cx);
    w.preview(file(CAT, "cat.png"), 1);
    w.until(|w| w.files.asked() == 1);
    w.cards.update(w.cx, |c, cx| {
        c.0.pop();
        cx.notify();
    });
    w.looks();
    assert!(matches!(w.step(CAT), Some(PreviewStep::Coming { .. })));
    w.files.release();
    w.settle();
    assert_eq!(w.step(CAT), None);
    assert_eq!(w.opened(), None);
    assert!(w.cache.hit(CAT, "cat.png", 5).is_some(), "kept");
    assert_eq!(w.said().as_deref(), Some("cat.png is ready to preview."));
    w.cache.clear();
}

#[gpui::test]
fn a_fetch_whose_screen_is_left_stops(cx: &mut TestAppContext) {
    let mut w = world("left", true, cx);
    w.preview(file(CAT, "cat.png"), 0);
    w.until(|w| w.files.asked() == 1);
    let leave = |w: &mut World<'_>, screen: u64| {
        w.session
            .update(w.cx, |s, cx| s.previews_left(screen.into(), cx));
    };
    leave(&mut w, SCREEN + 1);
    assert!(w.step(CAT).is_some(), "another screen's");
    leave(&mut w, SCREEN);
    assert_eq!(w.step(CAT), None);
    w.settle();
    w.files.release();
    assert_eq!(w.cache.hit(CAT, "cat.png", 5), None);
    assert_eq!(w.said(), None, "nobody to tell");
    w.cache.clear();
}

#[gpui::test]
fn a_fetch_whose_window_is_closed_stops(cx: &mut TestAppContext) {
    let mut w = world("closed", true, cx);
    w.preview(file(CAT, "cat.png"), 0);
    w.until(|w| w.files.asked() == 1);
    w.cx.update(|window, _| window.remove_window());
    w.settle();
    assert_eq!(w.step(CAT), None);
    w.files.release();
    assert_eq!(w.cache.hit(CAT, "cat.png", 5), None);
    w.cache.clear();
}

#[gpui::test]
fn at_most_two_are_fetched_at_once(cx: &mut TestAppContext) {
    let mut w = world("two", true, cx);
    // Two that go on for their Downloads, and a third.
    for (f, name) in [(CAT, "cat.png"), (DOG, "dog.png")] {
        w.preview(file(f, name), 0);
        w.session
            .read_with(w.cx, |s, _| assert!(s.kept_for_save(f, name, 5).is_some()));
    }
    w.until(|w| w.files.asked() == 2);
    w.preview(file(OWL, "owl.png"), 0);
    w.looks();
    assert_eq!(w.files.asked(), 2, "the third waits");
    w.files.release();
    w.until(|w| w.opened().is_some());
    assert_eq!(w.opened(), Some(w.cache.path(OWL, "owl.png")));
    assert!(
        w.cache.hit(CAT, "cat.png", 5).is_some(),
        "a Download took it: it went on"
    );
    w.cache.clear();
}

#[gpui::test]
fn a_failure_is_said_and_kept_until_asked_again(cx: &mut TestAppContext) {
    let mut w = world("failed", false, cx);
    let mut cat = file(CAT, "cat.png");
    // Its message says another size: never whole.
    cat.size_bytes = 9;
    w.preview(cat.clone(), 0);
    let failed = Some(PreviewStep::Failed(SaveFailure::Unreachable));
    w.until(|w| w.step(CAT) == failed);
    assert_eq!(
        w.said().as_deref(),
        Some("No preview of cat.png. Couldn't get a preview.")
    );
    assert_eq!(w.opened(), None);
    w.preview(cat, 0);
    assert!(matches!(w.step(CAT), Some(PreviewStep::Coming { .. })));
    w.settle();
    w.cache.clear();
}

/// Signed out for real, one file kept and another on its way, then quit at once: nothing of
/// Ada's stays or lands later, and what Bob keeps next does.
#[gpui::test]
fn signing_out_leaves_none_of_the_files(cx: &mut TestAppContext) {
    let mut w = world("sign-out", false, cx);
    w.preview(file(CAT, "cat.png"), 0);
    w.until(|w| w.opened().is_some());
    let slow = serve("200 OK", b"meow!", true);
    let cache = w.cache.clone();
    read_from(&w.session, &slow, &cache, w.cx);
    w.preview(file(DOG, "dog.png"), 0);
    w.until(|_| slow.asked() == 1);
    let root = w
        .cache
        .path(CAT, "x")
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    assert!(root.exists());
    w.session.update(w.cx, |s, cx| {
        s.sign_out(cx);
        assert!(!root.exists(), "gone as sign-out returns");
        s.at_quit(cx);
    });
    slow.release();
    w.settle();
    assert!(!root.exists(), "the one on its way never lands");
    assert_eq!(w.step(DOG), None);

    w.session
        .update(w.cx, |s, cx| s.sign_in_as(person("bob", 0xb0), cx))
        .unwrap();
    w.preview(file(OWL, "owl.png"), 0);
    w.until(|w| w.cache.hit(OWL, "owl.png", 5).is_some());
    w.settle();
    assert!(w.cache.hit(OWL, "owl.png", 5).is_some(), "Bob's stays");
    w.cache.clear();
}

/// Puts a file in `cache` as a run before left it.
fn left(cache: &Cache) -> PathBuf {
    let path = cache.path(CAT, "cat.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"meow!").unwrap();
    path
}

#[gpui::test]
fn a_launch_with_nobody_signed_in_clears_and_one_signed_in_keeps(cx: &mut TestAppContext) {
    let cache = Cache::new(folder("previews-launch"), Budget::APP);
    let path = left(&cache);
    let ada = live(Host::default(), Some(person("ada", 0xad)), cx);
    ada.update(cx, |s, cx| s.set_preview_cache(cache.clone(), cx));
    cx.run_until_parked();
    assert!(path.exists());
    ada.update(cx, |s, cx| s.at_quit(cx));
    assert!(path.exists(), "a session kept: still hers next time");
    let nobody = live(Host::default(), None, cx);
    nobody.update(cx, |s, cx| s.set_preview_cache(cache, cx));
    assert!(!path.exists());
}

#[gpui::test]
fn quitting_without_a_session_kept_leaves_none(cx: &mut TestAppContext) {
    let host = Host {
        base_url: Some("http://127.0.0.1:9".into()),
        vault: Some(Arc::new(Refusing)),
        ..Host::default()
    };
    let session = live(host, None, cx);
    let cache = Cache::new(folder("previews-unkept"), Budget::APP);
    session.update(cx, |s, cx| {
        s.set_preview_cache(cache.clone(), cx);
        assert!(s.sign_in_as(person("ada", 0xad), cx).is_err(), "not kept");
    });
    let path = left(&cache);
    session.update(cx, |s, cx| s.at_quit(cx));
    assert!(!path.exists());
}

#[gpui::test]
fn without_somewhere_to_keep_them_nothing_is_brought(cx: &mut TestAppContext) {
    let mut w = world("nowhere", false, cx);
    w.session.update(w.cx, |s, _| s.previews.cache = None);
    w.session.read_with(w.cx, |s, _| assert!(!s.can_preview()));
    w.preview(file(CAT, "cat.png"), 0);
    assert_eq!(w.session.read_with(w.cx, |s, _| s.preview_fetches()), 0);
}
