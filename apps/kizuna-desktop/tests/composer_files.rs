//! Files into the composer without its picker (G41), headless: dropped anywhere on the pane, or
//! pasted. They go in the order given, up to ten, each looked at off the UI thread; a folder,
//! a file gone and one too many are left out and said; nothing goes where you may not post, or
//! before the rules are agreed to; a file that vanishes before its bytes go fails in its tile.
//! A message of files alone sends (G114). A picture pasted leaves the disk once sent, removed
//! or signed out; files still being looked at as their thread closes wait in its tray.

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;
mod threads_world;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use composer_world::{Desk, is_begin, open, place};
use gpui::{
    AppContext as _, ClipboardEntry, ClipboardItem, ExternalPaths, FileDropEvent, Image,
    ImageFormat, InputEvent as _, Pixels, Point, TestAppContext, VisualTestContext, px, size,
};
use kizuna_client_core::backend::media::limits::TOO_MANY_ATTACHMENTS;
use kizuna_client_core::backend::{AccessReply, MediaCommand, RulesScreening};
use kizuna_client_view::composer::words;
use kizuna_desktop::shell::names::MAIN;
use kizuna_feature_composer::names::REPLY_COMPOSER;
use kizuna_feature_composer::{ComposerView, WallClock};
use kizuna_session::{ChannelId, Command, MessagingCommand};
use kizuna_ui_kit::composer::Dropping;
use support::world::id;
use support::{NOW_MS, find, snapshot, wait};

/// Files of a test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = format!("kizuna-composer-files-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// `name`, holding a few words.
    fn file(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, b"some words").unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Drops `paths` on the middle of the main pane, as the system hands them over.
fn drop_on_pane(paths: Vec<PathBuf>, cx: &mut VisualTestContext) {
    drop_at(place(MAIN, cx).center(), paths, cx);
}

fn drop_at(position: Point<Pixels>, paths: Vec<PathBuf>, cx: &mut VisualTestContext) {
    let paths = ExternalPaths(paths.into());
    for event in [
        FileDropEvent::Entered { position, paths },
        FileDropEvent::Pending { position },
        FileDropEvent::Submit { position },
    ] {
        cx.update(|window, cx| {
            window.dispatch_event(event.to_platform_input(), cx);
        });
        cx.run_until_parked();
    }
}

fn paste(entry: ClipboardEntry, cx: &mut VisualTestContext) {
    let item = ClipboardItem {
        entries: vec![entry],
    };
    cx.update(|_, cx| cx.write_to_clipboard(item));
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
}

/// Previews and pasted pictures are made in `folder`.
fn previews(desk: &Desk, folder: &Path, cx: &mut VisualTestContext) {
    let files = kizuna_session::MadeFiles::new(folder.to_path_buf());
    desk.session.update(cx, |s, cx| s.set_made_files(files, cx));
}

#[gpui::test]
fn files_dropped_on_the_pane_are_attached_in_order(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("drop");
    desk.focus(cx);
    let paths = ["b.pdf", "a.txt", "c.zip"].map(|name| folder.file(name));
    drop_on_pane(paths.to_vec(), cx);
    assert_eq!(desk.files(cx), ["b.pdf", "a.txt", "c.zip"]);
    let begun = desk.commands(is_begin);
    let Some(Command::Media(MediaCommand::BeginUpload {
        channel,
        size_bytes,
        ..
    })) = begun.first()
    else {
        panic!("the first began: {begun:?}")
    };
    assert_eq!((*channel, *size_bytes), (id("general"), 10));
    assert!(desk.focused(cx), "and the field has the keys: write on");
    assert!(desk.sends().is_empty(), "nothing sent by itself");
}

#[gpui::test]
fn what_cant_go_in_is_left_out_and_said(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("left-out");
    let gone = folder.0.join("gone.pdf");
    drop_on_pane(vec![folder.0.clone(), gone, folder.file("a.txt")], cx);
    assert_eq!(desk.files(cx), ["a.txt"]);
    let said = format!("{} Couldn't read gone.pdf.", words::NO_FOLDERS);
    assert!(desk.reads(&said, cx), "{}", snapshot(cx).root.outline());
    // Typing takes the words away.
    cx.simulate_input("x");
    cx.run_until_parked();
    assert!(!desk.reads(words::NO_FOLDERS, cx));
}

#[gpui::test]
fn of_fifty_files_the_first_ten_go_in(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("fifty");
    let paths = (0..50).map(|n| folder.file(&format!("{n:02}.txt")));
    drop_on_pane(paths.collect(), cx);
    let went = desk.files(cx);
    assert_eq!(went.len(), 10);
    assert_eq!(went.last().map(String::as_str), Some("09.txt"));
    assert_eq!(desk.commands(is_begin).len(), 10, "one request each");
    assert!(desk.reads(TOO_MANY_ATTACHMENTS, cx));
    // Full: one more adds nothing.
    drop_on_pane(vec![folder.file("more.txt")], cx);
    assert_eq!(desk.files(cx).len(), 10);
}

/// In the smallest window, under the longest tray, there is still a field to write in.
#[gpui::test]
fn ten_files_in_a_small_window_leave_the_field_and_send(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    cx.simulate_resize(size(px(360.0), px(480.0)));
    cx.run_until_parked();
    let folder = Folder::new("small");
    let paths = (0..10).map(|n| folder.file(&format!("{n}.txt")));
    drop_on_pane(paths.collect(), cx);
    assert_eq!(desk.files(cx).len(), 10);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (pane, tray) = (place(MAIN, cx), place("composer-tray", cx));
    let (field, send) = (place("text-editor-frame", cx), place("composer-send", cx));
    assert!(tray.size.height < pane.size.height * 0.25, "{tray:?}");
    assert!(tray.bottom() <= field.top() && field.bottom() <= send.top());
    assert!(send.bottom() <= pane.bottom(), "{send:?} in {pane:?}");
}

#[gpui::test]
fn a_channel_you_may_not_post_in_takes_no_files(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("read-only");
    desk.general(|c| c.can_post = false, cx);
    let dropping = desk.composer.read_with(cx, |c, _| c.dropping());
    let why = "You can read #general but not post.";
    assert_eq!(dropping, Some(Dropping::Refuses(why.into())));
    drop_on_pane(vec![folder.file("a.txt")], cx);
    assert!(desk.files(cx).is_empty() && desk.commands(is_begin).is_empty());
}

#[gpui::test]
fn before_the_rules_are_agreed_to_no_files_go_in(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("rules");
    let screening = RulesScreening {
        workspace: id("acme"),
        enabled: true,
        rules_channel: None,
        awaiting: true,
        agreed_at_ms: None,
    };
    desk.answer(
        |c| {
            use kizuna_client_core::backend::AccessCommand as A;
            matches!(c, Command::Access(A::FetchRulesScreening { .. }))
        },
        AccessReply::Screening(screening),
        cx,
    );
    drop_on_pane(vec![folder.file("a.txt")], cx);
    assert!(desk.files(cx).is_empty() && desk.commands(is_begin).is_empty());
}

#[gpui::test]
fn files_and_a_picture_pasted_are_attached(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("paste");
    previews(&desk, &folder.0.join("made"), cx);
    let paths = ExternalPaths(vec![folder.file("plan.pdf")].into());
    paste(ClipboardEntry::ExternalPaths(paths), cx);
    assert_eq!(desk.files(cx), ["plan.pdf"]);

    let png = include_bytes!("../../../deploy/desktop/icons/dev/linux-128.png");
    let picture = Image {
        format: ImageFormat::Png,
        bytes: png.to_vec(),
        id: 1,
    };
    paste(ClipboardEntry::Image(picture), cx);
    assert_eq!(desk.files(cx), ["plan.pdf", "Pasted picture.png"]);
    let begun = desk.commands(is_begin);
    let size = |c: &Command| match c {
        Command::Media(MediaCommand::BeginUpload { size_bytes, .. }) => *size_bytes,
        _ => 0,
    };
    assert_eq!(begun.last().map(size), u64::try_from(png.len()).ok());
    assert_eq!(desk.words(cx), "", "nothing typed");
}

#[gpui::test]
fn a_message_of_files_alone_sends_once_they_are_in(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("alone");
    drop_on_pane(vec![folder.file("plan.pdf")], cx);
    cx.simulate_keystrokes("enter");
    assert!(desk.sends().is_empty(), "not in yet");
    assert!(desk.reads(words::FILES_NOT_READY, cx), "and it says so");

    desk.uploaded(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let sent = desk.sends();
    let [Command::Messaging(MessagingCommand::SendMessage { text, options, .. })] = &sent[..]
    else {
        panic!("one message: {sent:?}")
    };
    assert_eq!(
        (text.as_str(), &options.files[..]),
        ("", &[id("plan.pdf")][..])
    );
    assert!(desk.files(cx).is_empty(), "the tray empties");
}

#[gpui::test]
fn a_file_that_vanishes_before_its_bytes_go_fails_in_its_tile(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("vanish");
    let path = folder.file("plan.pdf");
    drop_on_pane(vec![path.clone()], cx);
    std::fs::remove_file(path).unwrap();
    desk.tickets(cx);
    // Its stream ends on a thread of its own; the session looks in a few times a second.
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(10));
        wait(Duration::from_millis(250), cx);
        let tree = snapshot(cx);
        if find(&tree, "Link", |l| l == words::TRY_AGAIN).is_some() {
            assert_eq!(desk.files(cx), ["plan.pdf"], "still there, to remove");
            return;
        }
    }
    panic!("it never failed:\n{}", snapshot(cx).root.outline());
}

#[gpui::test]
fn files_dropped_on_a_thread_go_in_its_reply(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    threads_world::people(&desk.server, &desk.session, cx);
    threads_world::open_plan(&desk.server, &desk.session, cx);
    let folder = Folder::new("thread");
    // Opened with the keys: the files dragged in are the pointer's first move.
    let over = place(REPLY_COMPOSER, cx).center();
    drop_at(over, vec![folder.file("plan.pdf")], cx);
    let begun = desk.commands(is_begin);
    let [Command::Media(MediaCommand::BeginUpload { channel, .. })] = &begun[..] else {
        panic!("one file: {begun:?}")
    };
    assert_eq!(*channel, id("plan"));
    assert!(desk.files(cx).is_empty(), "none in the channel's message");
}

#[gpui::test]
fn files_dropped_on_the_composer_itself_are_attached(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("on-it");
    for (n, on) in ["composer", "text-editor-frame", "composer-attach"]
        .into_iter()
        .enumerate()
    {
        let over = place(on, cx).center();
        drop_at(over, vec![folder.file(&format!("{n}.pdf"))], cx);
        assert_eq!(desk.files(cx).len(), n + 1, "on {on}");
    }
}

/// A picture pasted in the field; its file, the one in `folder` (and its preview's).
fn paste_a_picture(folder: &Path, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    let png = include_bytes!("../../../deploy/desktop/icons/dev/linux-128.png");
    let picture = Image {
        format: ImageFormat::Png,
        bytes: png.to_vec(),
        id: 1,
    };
    paste(ClipboardEntry::Image(picture), cx);
    let made = in_folder(folder);
    assert_eq!(made.len(), 2, "the picture and its preview: {made:?}");
    made
}

fn in_folder(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|e| e.path()).collect()
}

#[gpui::test]
fn a_pasted_picture_leaves_the_disk_once_sent_or_removed(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("paste-gone");
    let made = folder.0.join("made");
    previews(&desk, &made, cx);
    paste_a_picture(&made, cx);
    let own = folder.file("mine.png");
    drop_on_pane(vec![own.clone()], cx);
    desk.uploaded(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(desk.sends().len(), 1);
    assert_eq!(in_folder(&made), Vec::<PathBuf>::new());
    assert!(own.exists(), "a file of the person's own is never touched");

    // Its tile removed.
    paste_a_picture(&made, cx);
    let file = desk.session.read_with(cx, |s, _| {
        let mut files = s.uploads().in_channel(id("general"));
        files.next().map(|u| u.id).unwrap()
    });
    let remove = kizuna_client_engine::MediaIntent::RemoveUpload { upload: file };
    desk.session.update(cx, |s, cx| {
        s.handle(kizuna_session::Intent::Media(remove), cx);
    });
    cx.run_until_parked();
    assert_eq!(in_folder(&made), Vec::<PathBuf>::new());
}

#[gpui::test]
fn signing_out_empties_the_folder_of_pasted_pictures(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("paste-sign-out");
    let made = folder.0.join("made");
    previews(&desk, &made, cx);
    paste_a_picture(&made, cx);
    // Left by a run that crashed.
    std::fs::write(made.join("pasted-1-0.png"), b"old").unwrap();
    desk.session.update(cx, |s, cx| s.sign_out(cx));
    assert_eq!(in_folder(&made), Vec::<PathBuf>::new());
}

#[gpui::test]
fn a_picture_waiting_in_the_tray_outlives_the_sweep(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("paste-sweep");
    let made = folder.0.join("made");
    previews(&desk, &made, cx);
    let waiting = paste_a_picture(&made, cx);
    let left = made.join("pasted-1-0.png");
    std::fs::write(&left, b"old").unwrap();
    let days_ago = std::time::SystemTime::now() - Duration::from_secs(3 * 24 * 60 * 60);
    for file in waiting.iter().chain([&left]) {
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(days_ago).unwrap();
    }
    // The next one made sweeps what no one waits for.
    let own = folder.file("mine.png");
    std::fs::copy(&waiting[0], &own).unwrap();
    let png = include_bytes!("../../../deploy/desktop/icons/dev/linux-128.png");
    std::fs::write(&own, png).unwrap();
    drop_on_pane(vec![own], cx);
    assert!(waiting.iter().all(|w| w.exists()), "still in the tray");
    assert!(!left.exists());
}

#[gpui::test]
fn files_still_being_looked_at_as_a_thread_closes_wait_in_its_tray(cx: &mut TestAppContext) {
    let (desk, cx) = open(cx);
    let folder = Folder::new("closed");
    let made = folder.0.join("made");
    previews(&desk, &made, cx);
    let plan: ChannelId = id("plan");
    let session = desk.session.clone();
    let reply = cx.update(|_, cx| {
        cx.new(|cx| {
            let wall: WallClock = Rc::new(|_| NOW_MS);
            let mut composer = ComposerView::new(session, cx.focus_handle(), wall, cx);
            composer.open(Some((Some(id("acme")), plan)), cx);
            composer
        })
    });
    let paths = ["a.pdf", "b.txt"].map(|name| folder.file(name));
    let given = [paths.to_vec(), vec![folder.0.clone()]].concat();
    // The panel closes before any has been looked at: nothing has run since.
    cx.update(|_, cx| {
        reply.update(cx, |c, cx| {
            c.drop_files(given, cx);
            c.open(None, cx);
        });
    });
    let gone = reply.downgrade();
    drop(reply);
    cx.run_until_parked();
    assert!(gone.upgrade().is_none(), "the composer went with its panel");
    let waiting = desk.session.read_with(cx, |s, _| {
        let files = s.uploads().in_channel(plan);
        files.map(|u| u.filename.clone()).collect::<Vec<_>>()
    });
    assert_eq!(waiting, ["a.pdf", "b.txt"]);
    assert!(desk.reads(words::NO_FOLDERS, cx), "and the rest is said");
}
