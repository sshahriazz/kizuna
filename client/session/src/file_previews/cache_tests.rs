//! The preview cache: keyed by file id, reused only whole, kept within its age and bytes,
//! never trimming what is in use.

use std::time::{Duration, SystemTime};

use super::*;
use crate::save_file::tests::folder;

const CAT: AttachmentId = AttachmentId::from_u128(1);
const DOG: AttachmentId = AttachmentId::from_u128(2);
const OWL: AttachmentId = AttachmentId::from_u128(3);

fn cache(name: &str, bytes: u64) -> Cache {
    Cache::new(
        folder(&format!("preview-{name}")),
        Budget {
            bytes,
            age: Duration::from_secs(60 * 60),
        },
    )
}

/// `file` kept as `name` with `bytes`, last used `ago`.
fn put(cache: &Cache, file: AttachmentId, name: &str, bytes: &[u8], ago: Duration) -> PathBuf {
    let hold = cache.hold(file);
    let temp = hold.temp().unwrap_or_else(|e| panic!("a temp file: {e}"));
    std::fs::write(&temp.path, bytes).unwrap_or_default();
    drop(temp.file);
    let path = hold
        .place(&temp.path, name)
        .unwrap_or_else(|e| panic!("placed: {e}"));
    if let Ok(f) = std::fs::File::options().write(true).open(&path) {
        let _ = f.set_modified(SystemTime::now() - ago);
    }
    path
}

#[test]
fn a_file_is_kept_by_its_id_under_its_safe_name() {
    let c = cache("key", 1 << 20);
    let cat = c.path(CAT, "report.pdf");
    assert!(cat.ends_with(format!("{CAT}/report.pdf")));
    assert_ne!(
        c.path(DOG, "report.pdf"),
        cat,
        "two files, one name: two places"
    );
    assert!(
        c.path(CAT, "../../etc/passwd")
            .ends_with(format!("{CAT}/passwd")),
        "never outside its folder"
    );
    assert!(c.path(CAT, "").ends_with(format!("{CAT}/Download")));
    c.clear();
}

#[test]
fn only_a_whole_copy_is_reused_and_then_touched() {
    let c = cache("reuse", 1 << 20);
    assert_eq!(c.hit(CAT, "cat.png", 5), None, "nothing kept yet");
    let path = put(&c, CAT, "cat.png", b"meow!", Duration::from_secs(600));
    assert_eq!(
        c.hit(CAT, "cat.png", 4),
        None,
        "not the size its message said"
    );
    let before = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    assert_eq!(c.hit(CAT, "cat.png", 5), Some(path.clone()));
    let after = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    assert!(after > before, "a hit is touched, so it goes last");
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap_or(&path))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert_eq!(left.len(), 1, "no temporary file left beside it");
    #[cfg(target_os = "macos")]
    {
        let mark = std::process::Command::new("/usr/bin/xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(&path)
            .output()
            .map(|o| o.status.success());
        assert_eq!(
            mark.ok(),
            Some(true),
            "marked as from the internet, as Downloads are"
        );
    }
    c.clear();
}

#[test]
fn trimming_drops_the_old_then_the_least_recently_used() {
    let c = cache("budget", 10);
    let hour = Duration::from_secs(60 * 60);
    let old = put(&c, CAT, "cat.png", b"1234", hour * 2);
    let used = put(&c, DOG, "dog.png", b"123456", Duration::from_secs(60));
    let newest = put(&c, OWL, "owl.png", b"123456", Duration::from_secs(1));
    c.trim(SystemTime::now());
    assert!(!old.exists(), "past its age");
    assert!(
        !used.exists(),
        "12 bytes over a budget of 10: the least recently used goes"
    );
    assert!(newest.exists());
    c.clear();
}

#[test]
fn trimming_never_drops_what_is_in_use() {
    let c = cache("keep", 4);
    let hour = Duration::from_secs(60 * 60);
    let shown = put(&c, CAT, "cat.png", b"123456", hour * 2);
    let other = put(&c, DOG, "dog.png", b"12", Duration::ZERO);
    let empty = c.path(OWL, "owl.png");
    let empty = empty.parent().unwrap_or(&empty);
    std::fs::create_dir_all(empty).unwrap_or_default();
    let held = c.hold(CAT);
    c.trim(SystemTime::now());
    assert!(empty.exists(), "its file is still to come");
    assert!(shown.exists(), "shown: kept, old and over budget as it is");
    assert!(!other.exists(), "the file in use counts toward the budget");
    drop(held);
    c.trim(SystemTime::now());
    assert!(!shown.exists(), "let go, it goes as any other");
    c.clear();
}

#[test]
fn a_file_landing_as_the_cache_is_cleared_never_stays() {
    let c = cache("cleared", 1 << 20);
    let hold = c.hold(CAT);
    let temp = hold.temp().unwrap_or_else(|e| panic!("a temp file: {e}"));
    c.clear();
    assert!(hold.place(&temp.path, "cat.png").is_err());
    assert!(hold.temp().is_err(), "nor begun again");
    hold.discard(&temp.path);
    assert!(!c.path(CAT, "cat.png").exists());
    // The next person's is held after the clear.
    let theirs = put(&c, CAT, "cat.png", b"meow!", Duration::ZERO);
    assert!(theirs.exists());
    hold.discard(&temp.path);
    assert!(theirs.exists());
    c.clear();
}

#[test]
fn clearing_while_files_land_leaves_nothing() {
    let c = cache("race", 1 << 20);
    for _ in 0..20 {
        let landing: Vec<_> = [CAT, DOG, OWL]
            .into_iter()
            .map(|file| {
                let hold = c.hold(file);
                std::thread::spawn(move || {
                    if let Ok(temp) = hold.temp() {
                        // As `Hold::place` does, without marking it (slow).
                        let _ = hold.settle(&temp.path, "x.png");
                    }
                })
            })
            .collect();
        c.clear();
        for l in landing {
            let _ = l.join();
        }
        assert!(
            !c.path(CAT, "x")
                .parent()
                .is_some_and(|d| { d.parent().is_some_and(std::path::Path::exists) })
        );
    }
}

/// One file can't be removed (its folder is read-only): the others go all the same.
#[cfg(unix)]
#[test]
fn clearing_goes_on_past_a_file_it_can_t_remove() {
    use std::os::unix::fs::PermissionsExt as _;
    let c = cache("stuck", 1 << 20);
    let owl = put(&c, OWL, "owl.png", b"hoot", Duration::ZERO);
    let others: Vec<PathBuf> = [CAT, DOG]
        .into_iter()
        .chain((10..30).map(AttachmentId::from_u128))
        .map(|file| put(&c, file, "x.png", b"meow!", Duration::ZERO))
        .collect();
    let dir = owl.parent().unwrap_or(&owl);
    let mode = |mode| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode));
    mode(0o500).unwrap_or_default();
    c.clear();
    assert!(owl.exists(), "it couldn't go");
    assert!(others.iter().all(|p| !p.exists()), "the rest did");
    mode(0o700).unwrap_or_default();
    c.clear();
    assert!(!dir.exists(), "gone the next time");
}
