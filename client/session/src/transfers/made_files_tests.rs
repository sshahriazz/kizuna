use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::TestAppContext;

use super::{MadeFiles, MadeFor};
use crate::Host;
use crate::file_previews::tests::{Refusing, live, person};

/// A folder of the test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(of: &str) -> Self {
        let name = format!("kizuna-made-files-{of}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }

    fn previews(&self) -> PathBuf {
        self.0.join("previews")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How many files are in `folder`.
fn count(folder: &Path) -> usize {
    std::fs::read_dir(folder).into_iter().flatten().count()
}

/// A file named `name` in `folder`, last written `age` ago.
fn left_over(folder: &Path, name: &str, age: Duration) -> PathBuf {
    std::fs::create_dir_all(folder).expect("the folder");
    let path = folder.join(name);
    std::fs::write(&path, b"a").expect("a file");
    let file = std::fs::File::options().write(true).open(&path);
    let at = SystemTime::now() - age;
    let set = file.and_then(|f| f.set_modified(at));
    set.expect("its time");
    path
}

const HOUR: Duration = Duration::from_secs(60 * 60);

#[test]
fn one_dropped_is_deleted_and_one_handed_over_stays_until_done_with() {
    let folder = Folder::new("dropped");
    let files = MadeFiles::new(folder.previews());
    let making = files.making();
    let made = making.write(MadeFor::Pasted, "png", b"a picture");
    let made = made.expect("written");
    let path = made.path().to_path_buf();
    assert_eq!(std::fs::read(&path).expect("there"), b"a picture");
    drop(made);
    assert!(!path.exists());

    let made = making.write(MadeFor::Pasted, "png", b"another");
    let made = made.expect("written");
    let path = made.path().to_path_buf();
    made.hand_over();
    assert!(path.is_file());
    files.done_with(&path);
    assert_eq!(count(&folder.previews()), 0);
}

#[test]
fn a_file_the_person_attached_is_never_removed() {
    let folder = Folder::new("theirs");
    let files = MadeFiles::new(folder.previews());
    let theirs = left_over(&folder.0, "notes.txt", 90 * 24 * HOUR);
    files.done_with(&theirs);
    files.clear();
    files.sweep(SystemTime::now());
    assert!(theirs.is_file());
}

#[test]
fn nothing_is_made_after_the_folder_is_emptied() {
    let folder = Folder::new("emptied");
    let files = MadeFiles::new(folder.previews());
    let before = files.making();
    let made = before.write(MadeFor::Pasted, "png", b"a");
    let made = made.expect("written");
    made.hand_over();
    left_over(&folder.previews(), "pasted-of-another-run.png", HOUR);
    files.clear();
    assert_eq!(count(&folder.previews()), 0);
    // Being looked at as the person signed out: it never lands.
    assert!(before.write(MadeFor::Pasted, "png", b"late").is_err());
    assert_eq!(count(&folder.previews()), 0);
    // The next person's do.
    let next = files.making().write(MadeFor::Preview, "jpg", b"b");
    assert!(next.is_ok());
}

#[test]
fn quitting_takes_this_runs_alone() {
    let folder = Folder::new("quitting");
    let files = MadeFiles::new(folder.previews());
    let made = files.making().write(MadeFor::Pasted, "png", b"a");
    let made = made.expect("written");
    made.hand_over();
    let other = left_over(&folder.previews(), "pasted-another-copy.png", HOUR);
    files.clear_this_runs();
    assert_eq!(count(&folder.previews()), 1);
    assert!(other.is_file());
}

#[test]
fn the_sweep_takes_what_a_crash_left_and_never_what_still_waits() {
    let folder = Folder::new("sweep");
    let files = MadeFiles::new(folder.previews());
    let made = files.making().write(MadeFor::Pasted, "png", b"a");
    let made = made.expect("written");
    let waiting = made.path().to_path_buf();
    made.hand_over();
    let old = left_over(&folder.previews(), "preview-1-0.jpg", 25 * HOUR);
    let recent = left_over(&folder.previews(), "pasted-2-0.png", 23 * HOUR);
    let other = left_over(&folder.previews(), "something-else", 25 * HOUR);
    files.sweep(SystemTime::now());
    assert_eq!((old.exists(), recent.exists()), (false, true));
    assert!(other.exists(), "not one of these");
    // Two days on, in its tray still.
    files.sweep(SystemTime::now() + 48 * HOUR);
    assert_eq!((waiting.exists(), recent.exists()), (true, false));
}

#[cfg(unix)]
#[test]
fn the_folder_is_the_persons_alone_and_never_a_link() {
    use std::os::unix::fs::PermissionsExt as _;

    let folder = Folder::new("alone");
    let files = MadeFiles::new(folder.previews());
    let made = files.making().write(MadeFor::Preview, "jpg", b"a");
    let made = made.expect("written");
    let mode = |path: &Path| {
        let meta = std::fs::metadata(path).expect("there");
        meta.permissions().mode() & 0o777
    };
    assert_eq!(
        (mode(&folder.previews()), mode(made.path())),
        (0o700, 0o600)
    );

    let elsewhere = folder.0.join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("a folder");
    let link = folder.0.join("link");
    std::os::unix::fs::symlink(&elsewhere, &link).expect("a link");
    let files = MadeFiles::new(link);
    assert!(files.making().write(MadeFor::Pasted, "png", b"a").is_err());
    assert_eq!(count(&elsewhere), 0);
    // Nor is what it leads to swept.
    let theirs = left_over(&elsewhere, "pasted-1-0.png", 48 * HOUR);
    files.sweep(SystemTime::now());
    assert!(theirs.exists());
}

#[gpui::test]
fn a_launch_with_nobody_signed_in_clears_and_one_signed_in_keeps(cx: &mut TestAppContext) {
    let folder = Folder::new("launch");
    let left = left_over(&folder.previews(), "pasted-1-0.png", HOUR);
    let old = left_over(&folder.previews(), "pasted-0-0.png", 25 * HOUR);
    let files = || MadeFiles::new(folder.previews());
    let ada = live(Host::default(), Some(person("ada", 0xad)), cx);
    ada.update(cx, |s, cx| s.set_made_files(files(), cx));
    cx.run_until_parked();
    assert_eq!((left.exists(), old.exists()), (true, false));
    // Quitting, her session kept: this run's go, since a tray doesn't outlive the app.
    let made = ada.read_with(cx, |s, _| s.made_files().map(MadeFiles::making));
    let made = made.expect("somewhere to make them");
    let made = made.write(MadeFor::Pasted, "png", b"a").expect("written");
    let path = made.path().to_path_buf();
    made.hand_over();
    ada.update(cx, |s, cx| s.at_quit(cx));
    assert_eq!((left.exists(), path.exists()), (true, false));

    let nobody = live(Host::default(), None, cx);
    nobody.update(cx, |s, cx| s.set_made_files(files(), cx));
    assert!(!left.exists());
}

#[gpui::test]
fn quitting_without_a_session_kept_leaves_none(cx: &mut TestAppContext) {
    let folder = Folder::new("unkept");
    let host = Host {
        base_url: Some("http://127.0.0.1:9".into()),
        vault: Some(Arc::new(Refusing)),
        ..Host::default()
    };
    let session = live(host, None, cx);
    session.update(cx, |s, cx| {
        s.set_made_files(MadeFiles::new(folder.previews()), cx);
        assert!(s.sign_in_as(person("ada", 0xad), cx).is_err(), "not kept");
    });
    let left = left_over(&folder.previews(), "pasted-1-0.png", HOUR);
    session.update(cx, |s, cx| s.at_quit(cx));
    assert!(!left.exists());
}
