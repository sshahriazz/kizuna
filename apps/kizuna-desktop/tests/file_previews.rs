//! Previewing a message's files in the app (docs/04 §9.6 "Attachments"), live and headless,
//! against a server that counts what it sends: Preview brings a file once and hands it to the
//! system's previewer; its Download takes that copy, and a Preview asked while the Download is
//! on its way waits for it, and the card says how the Download ended. A held Space asks once,
//! and a file landing meanwhile opens as it is let go. Scrolled out of view it goes on; left, it
//! stops.

#![allow(clippy::unwrap_used)]

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px};
#[cfg(target_os = "macos")]
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke};
use kizuna_client_core::backend::Body;
use kizuna_client_core::backend::media::{FileState, MediaFile};
use kizuna_desktop::app_view::AppView;
use kizuna_desktop::shell::Place;
use kizuna_session::{
    Budget, Cache, ChatMessage, Command, CommandId, Event, History, MessageKind, MessagingCommand,
    MessagingReply, Reply, Session,
};
use support::admin::{outline, press, tab_to};
use support::files::{Files, give_links};
use support::pictures::files_window;
use support::world::{id, shell};
use support::{NOW_MS, TestServer, activate, find, poke, snapshot};

const BYTES: &[u8] = b"a report";

struct World<'a> {
    view: Entity<AppView>,
    server: TestServer,
    session: Entity<Session>,
    files: Files,
    answered: Vec<CommandId>,
    /// The test's own folder: its cache and its Downloads.
    dir: PathBuf,
    cx: &'a mut VisualTestContext,
}

/// #general open on a message with report.pdf.
fn world<'a>(name: &str, cx: &'a mut TestAppContext) -> World<'a> {
    world_after(name, 0, cx)
}

/// The same after `older` messages.
fn world_after<'a>(name: &str, older: u64, cx: &'a mut TestAppContext) -> World<'a> {
    // Its downloads wait for their links on threads that wake the session: allowed, as nothing
    // checked here depends on when.
    cx.executor().allow_parking();
    let files = Files::serve(BYTES.to_vec(), "application/pdf");
    let (view, server, session, cx) = files_window(&files, None, cx);
    let dir = std::env::temp_dir().join(format!("kizuna-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Downloads")).unwrap();
    session.update(cx, |s, cx| {
        s.set_preview_cache(Cache::new(dir.join("files"), Budget::APP), cx);
        s.set_downloads_folder(dir.join("Downloads"));
    });
    let report = MediaFile {
        id: id("report"),
        channel: Some(id("general")),
        state: FileState::Ready,
        filename: "report.pdf".into(),
        content_type: "application/pdf".into(),
        size_bytes: BYTES.len() as u64,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    };
    let kind = MessageKind::Text(Body::plain("The report"));
    let mut m = ChatMessage::new(
        id("general"),
        id("m1"),
        older + 1,
        id("aiko"),
        kind,
        NOW_MS - 60_000,
    );
    m.attachments = vec![report];
    let mut messages: Vec<ChatMessage> = (1..=older)
        .map(|n| {
            ChatMessage::new(
                id("general"),
                id(&format!("older-{n}")),
                n,
                id("aiko"),
                MessageKind::Text(Body::plain(format!("Line {n}."))),
                NOW_MS - 120_000,
            )
        })
        .collect();
    messages.push(m);
    let history = History {
        messages,
        more_before: false,
        more_after: false,
        last_seq: older + 1,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    let asked = server
        .sent(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. })))
        .expect("the open channel asked for its history");
    let reply = Reply::Messaging(MessagingReply::History(history));
    server.say(Event::Reply(asked, Ok(reply)));
    poke(&session, cx);
    // In front: a preview opens nowhere else.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    World {
        view,
        server,
        session,
        files,
        answered: Vec::new(),
        dir,
        cx,
    }
}

impl World<'_> {
    fn links(&mut self) {
        give_links(&self.server, &self.session, &mut self.answered, self.cx);
    }

    /// Lets real threads and the session's timers go on, giving links, until `done`.
    fn until(&mut self, done: impl Fn(&mut Self) -> bool) {
        for _ in 0..400 {
            self.links();
            self.cx.executor().advance_clock(Duration::from_millis(250));
            self.cx.run_until_parked();
            if done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("never settled:\n{}", outline(self.cx));
    }

    fn opened(&mut self) -> Option<PathBuf> {
        self.cx.previewed_file().map(|(path, _)| path)
    }

    fn downloaded(&self) -> PathBuf {
        self.dir.join("Downloads/report.pdf")
    }

    fn fetches(&self) -> u64 {
        self.session.read_with(self.cx, |s, _| s.preview_fetches())
    }

    fn has(&mut self, button: &str) -> bool {
        find(&snapshot(self.cx), "Button", |l| l == button).is_some()
    }

    /// Lets the session look in on its fetches a few times, giving no links.
    fn looks(&mut self) {
        for _ in 0..8 {
            self.cx.executor().advance_clock(Duration::from_millis(250));
            self.cx.run_until_parked();
        }
    }

    /// Turns the wheel over the message list until report.pdf's card is drawn (`shown`), or
    /// isn't.
    fn wheel_until(&mut self, shown: bool) {
        let size = self.cx.update(|window, _| window.viewport_size());
        let up = if shown { -1. } else { 1. };
        for _ in 0..60 {
            let tree = snapshot(self.cx);
            let there = find(&tree, "Group", |l| l.starts_with("File report.pdf"));
            if there.is_some() == shown {
                return;
            }
            self.cx.simulate_event(ScrollEvent {
                position: point(size.width / 2., size.height / 2.),
                delta: ScrollDelta::Pixels(point(px(0.), px(120. * up))),
                ..ScrollEvent::default()
            });
            self.cx.executor().advance_clock(Duration::from_millis(16));
            self.cx.run_until_parked();
        }
        panic!("shown: {shown} never came:\n{}", outline(self.cx));
    }

    fn said_ready(&mut self) -> bool {
        outline(self.cx).contains("report.pdf is ready to preview.")
    }

    /// Space pressed down; `held`: the key repeating.
    #[cfg(target_os = "macos")]
    fn space(&mut self, held: bool) {
        self.cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("space").unwrap(),
            is_held: held,
            prefer_character_input: false,
        });
        self.cx.run_until_parked();
    }
}

impl Drop for World<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn holds_the_file(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|b| b == BYTES)
}

#[gpui::test]
fn a_download_after_a_preview_takes_its_copy(cx: &mut TestAppContext) {
    let mut w = world("preview-first", cx);
    press("Preview report.pdf", w.cx);
    assert!(w.has("Stop getting a preview of report.pdf"));
    w.until(|w| w.opened().is_some());
    assert!(w.opened().is_some_and(|p| holds_the_file(&p)));
    assert!(w.has("Preview report.pdf"), "at rest again");
    assert_eq!(w.files.served(), 1);

    press("Download report.pdf", w.cx);
    w.until(|w| w.has("Open report.pdf"));
    assert!(holds_the_file(&w.downloaded()));
    assert_eq!(w.files.served(), 1, "the server sent it once");
}

#[gpui::test]
fn a_preview_while_its_download_runs_waits_for_it(cx: &mut TestAppContext) {
    let mut w = world("download-first", cx);
    press("Download report.pdf", w.cx);
    press("Preview report.pdf", w.cx);
    w.until(|w| w.opened().is_some());
    assert_eq!(w.opened(), Some(w.downloaded()), "the saved copy is shown");
    assert_eq!(w.fetches(), 0);
    assert_eq!(w.files.served(), 1, "the server sent it once");
}

#[gpui::test]
fn a_download_while_its_preview_comes_takes_that_one(cx: &mut TestAppContext) {
    let mut w = world("both", cx);
    press("Preview report.pdf", w.cx);
    press("Download report.pdf", w.cx);
    w.until(|w| w.has("Open report.pdf"));
    w.until(|w| w.has("Preview report.pdf"));
    assert!(holds_the_file(&w.downloaded()));
    assert_eq!(w.files.served(), 1, "the server sent it once");
    assert_eq!(
        w.opened(),
        None,
        "focus went on to Download: nothing opened"
    );
}

#[gpui::test]
fn a_preview_goes_on_alone_when_its_download_is_stopped(cx: &mut TestAppContext) {
    let mut w = world("download-stopped", cx);
    press("Download report.pdf", w.cx);
    press("Stop downloading report.pdf", w.cx);
    press("Preview report.pdf", w.cx);
    w.until(|w| w.opened().is_some());
    assert_eq!(w.fetches(), 1);
    assert!(!w.downloaded().exists());
}

/// Space is Preview's key on macOS only.
#[cfg(target_os = "macos")]
#[gpui::test]
fn a_held_space_asks_once(cx: &mut TestAppContext) {
    let mut w = world("held", cx);
    tab_to("Button", "Preview report.pdf", w.cx);
    w.space(false);
    for _ in 0..5 {
        w.space(true);
    }
    assert_eq!(w.fetches(), 1);
    assert!(
        w.has("Stop getting a preview of report.pdf"),
        "the repeats didn't stop it"
    );
    // It fails: the repeats neither clear that nor try again.
    w.files.fail_next(1);
    w.until(|w| w.has("Preview report.pdf"));
    w.space(true);
    assert_eq!(w.fetches(), 1);
    assert!(
        outline(w.cx).contains("Try again"),
        "the failure stays:\n{}",
        outline(w.cx)
    );
    // Pressed anew, it opens; its own key closes the preview.
    w.space(false);
    w.until(|w| w.opened().is_some());
    let (_, closes) = w.cx.previewed_file().unwrap();
    assert!(closes.iter().any(|k| k.key() == "space"), "{closes:?}");
}

/// The file lands while Space repeats: GPUI would drop the preview, so it opens as Space is let
/// go.
#[cfg(target_os = "macos")]
#[gpui::test]
fn a_file_landing_while_space_is_held_opens_as_it_is_let_go(cx: &mut TestAppContext) {
    let mut w = world("landed-held", cx);
    tab_to("Button", "Preview report.pdf", w.cx);
    w.space(false);
    w.space(true);
    w.until(|w| {
        w.space(true);
        w.has("Preview report.pdf")
    });
    w.space(true);
    assert_eq!(w.files.served(), 1, "here");
    assert_eq!(w.opened(), None, "not while its repeats come");
    w.cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    w.cx.run_until_parked();
    assert!(w.opened().is_some_and(|p| holds_the_file(&p)));
    assert!(!w.said_ready());
    assert_eq!(w.fetches(), 1);
}

/// Focus gone while it waits for the key: nothing opens, and the person hears that it is ready.
#[cfg(target_os = "macos")]
#[gpui::test]
fn a_file_landing_while_space_is_held_is_said_if_focus_moves_on(cx: &mut TestAppContext) {
    let mut w = world("landed-left", cx);
    tab_to("Button", "Preview report.pdf", w.cx);
    w.space(false);
    w.until(|w| {
        w.space(true);
        w.has("Preview report.pdf")
    });
    w.space(true);
    assert_eq!(w.opened(), None);
    w.cx.simulate_keystrokes("tab");
    w.cx.run_until_parked();
    assert_eq!(w.opened(), None);
    assert!(w.said_ready(), "{}", outline(w.cx));
}

#[gpui::test]
fn scrolled_out_of_view_it_goes_on_and_shows_so_when_it_is_back(cx: &mut TestAppContext) {
    let mut w = world_after("scrolled", 80, cx);
    w.wheel_until(true);
    press("Preview report.pdf", w.cx);
    assert!(w.has("Stop getting a preview of report.pdf"));
    w.wheel_until(false);
    w.looks();
    w.wheel_until(true);
    let there = outline(w.cx);
    assert!(
        there.contains("ProgressIndicator \"Getting a preview of report.pdf\""),
        "still on its way:\n{there}"
    );
    assert!(w.has("Stop getting a preview of report.pdf"));
    // It lands out of view: said, kept, and opened at once when asked for.
    w.wheel_until(false);
    w.until(World::said_ready);
    assert_eq!(w.opened(), None);
    w.wheel_until(true);
    press("Preview report.pdf", w.cx);
    assert!(w.opened().is_some_and(|p| holds_the_file(&p)));
    assert_eq!(w.files.served(), 1);
    assert_eq!(w.fetches(), 1);
}

#[gpui::test]
fn leaving_its_channel_stops_it(cx: &mut TestAppContext) {
    let mut w = world("left", cx);
    press("Preview report.pdf", w.cx);
    let report = id("report");
    let stands = |w: &mut World<'_>| {
        w.session
            .read_with(w.cx, |s, _| s.file_saves().preview(report))
    };
    assert!(stands(&mut w).is_some());
    let nav = shell(&w.view, w.cx).read_with(w.cx, |s, _| s.nav().clone());
    nav.update(w.cx, |n, cx| n.open(Place::Channel(id("design")), cx));
    w.cx.run_until_parked();
    assert_eq!(stands(&mut w), None);
    for _ in 0..20 {
        w.links();
        w.looks();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(w.files.served(), 0, "nothing was read");
    assert!(!w.said_ready());
}

/// The preview's read fails and the Download that shared it asks for itself: the card says the
/// file was saved.
#[gpui::test]
fn a_download_that_ends_well_after_its_preview_failed_says_so(cx: &mut TestAppContext) {
    let mut w = world("preview-fails", cx);
    w.files.fail_next(1);
    press("Preview report.pdf", w.cx);
    press("Download report.pdf", w.cx);
    w.until(|w| w.has("Open report.pdf"));
    w.until(|w| w.has("Preview report.pdf"));
    let card = outline(w.cx);
    assert!(card.contains("saved to downloads"), "{card}");
    assert!(!card.contains("Try again"), "{card}");
}

/// Both fail, `first` asked for before `second`: the card says how the Download ended, and Try
/// again downloads.
fn both_fail(name: &str, first: &str, second: &str, cx: &mut TestAppContext) {
    let mut w = world(name, cx);
    w.files.fail_next(2);
    press(first, w.cx);
    press(second, w.cx);
    w.until(|w| w.has("Preview report.pdf") && w.has("Download report.pdf"));
    let card = outline(w.cx);
    assert!(card.contains("Try again"), "{card}");
    assert_eq!(w.files.served(), 0);
    tab_to("Link", "Try again", w.cx);
    activate(w.cx, "enter");
    w.until(|w| w.has("Open report.pdf"));
    assert!(holds_the_file(&w.downloaded()));
    assert_eq!(w.opened(), None);
}

#[gpui::test]
fn when_a_preview_then_its_download_fail_try_again_downloads(cx: &mut TestAppContext) {
    both_fail("both-p", "Preview report.pdf", "Download report.pdf", cx);
}

#[gpui::test]
fn when_a_download_then_its_preview_fail_try_again_downloads(cx: &mut TestAppContext) {
    both_fail("both-d", "Download report.pdf", "Preview report.pdf", cx);
}
