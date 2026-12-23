//! Files into the composer without its picker (G41), headless: dropped anywhere on the pane, or
//! pasted. They go in the order given, up to ten, each looked at off the UI thread; a folder,
//! a file gone and one too many are left out and said; nothing goes where you may not post, or
//! before the rules are agreed to; a file that vanishes before its bytes go fails in its tile.
//! A message of files alone sends (G114).

#![allow(clippy::unwrap_used)]

mod composer_world;
mod support;
mod threads_world;

use std::path::{Path, PathBuf};
use std::time::Duration;

use composer_world::{Desk, is_begin, open, place};
use gpui::{
    ClipboardEntry, ClipboardItem, ExternalPaths, FileDropEvent, Image, ImageFormat,
    InputEvent as _, Pixels, Point, TestAppContext, VisualTestContext,
};
use kizuna_client_core::backend::media::limits::TOO_MANY_ATTACHMENTS;
use kizuna_client_core::backend::{AccessReply, MediaCommand, RulesScreening};
use kizuna_client_view::composer::words;
use kizuna_desktop::shell::names::MAIN;
use kizuna_feature_composer::names::REPLY_COMPOSER;
use kizuna_session::{Command, MessagingCommand};
use kizuna_ui_kit::composer::Dropping;
use support::world::id;
use support::{find, snapshot, wait};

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

/// The composer's previews and pasted pictures go in `folder`.
fn previews(desk: &Desk, folder: &Path, cx: &mut VisualTestContext) {
    let folder = folder.to_path_buf();
    desk.composer
        .update(cx, |c, _| c.set_previews_folder(folder));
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
