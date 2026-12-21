//! Downloads written whole or not at all, under a free name, never into each other.

use std::sync::Arc;

use super::*;
use crate::save_file::tests::folder;

/// The download endpoint, answering `times` requests with `status` and `body`.
fn serving(status: &'static str, body: &'static [u8], times: usize) -> String {
    use std::io::Read as _;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().expect("its address"));
    std::thread::spawn(move || {
        for _ in 0..times {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            std::thread::spawn(move || {
                let mut asked = [0u8; 4096];
                let _ = stream.read(&mut asked);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            });
        }
    });
    base
}

const CAT: AttachmentId = AttachmentId::from_u128(1);

fn left_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn a_whole_file_lands_under_a_free_name_and_counts_its_bytes() {
    let dir = folder("whole");
    std::fs::write(dir.join("cat.png"), b"old").unwrap_or_default();
    let shared = Shared::default();
    let base = serving("200 OK", b"meow!", 1);
    let ended = save(
        Some(&base),
        "/f?token=t",
        &dir,
        (CAT, "cat.png"),
        5,
        &shared,
    );
    let into = dir.join("cat (2).png");
    assert_eq!(ended, Ok(into.to_string_lossy().into_owned()));
    assert_eq!(std::fs::read(&into).unwrap_or_default(), b"meow!");
    assert_eq!(
        std::fs::read(dir.join("cat.png")).unwrap_or_default(),
        b"old"
    );
    assert_eq!(shared.got.load(Ordering::Relaxed), 5);
    assert_eq!(
        left_in(&dir),
        vec!["cat (2).png", "cat.png"],
        "no temporary file left"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_short_or_refused_download_leaves_no_file() {
    let dir = folder("short");
    let shared = Shared::default();
    let short = serving("200 OK", b"me", 1);
    let ended = save(
        Some(&short),
        "/f?token=t",
        &dir,
        (CAT, "cat.png"),
        5,
        &shared,
    );
    assert_eq!(ended, Err(SaveFailure::Unreachable));
    let gone = serving("404 Not Found", b"", 1);
    let ended = save(
        Some(&gone),
        "/f?token=t",
        &dir,
        (CAT, "cat.png"),
        5,
        &shared,
    );
    assert_eq!(ended, Err(SaveFailure::Unavailable), "its link turned away");
    let offline = save(None, "/f?token=t", &dir, (CAT, "cat.png"), 5, &shared);
    assert_eq!(offline, Err(SaveFailure::Unreachable));
    assert!(left_in(&dir).is_empty(), "nothing left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_downloads_of_one_name_at_once_both_land_whole() {
    let dir = Arc::new(folder("both"));
    let base = Arc::new(serving("200 OK", b"meow!", 2));
    let runs: Vec<_> = [1u128, 2]
        .into_iter()
        .map(|n| {
            let (dir, base) = (Arc::clone(&dir), Arc::clone(&base));
            std::thread::spawn(move || {
                let file = AttachmentId::from_u128(n);
                save(
                    Some(&base),
                    "/f?token=t",
                    &dir,
                    (file, "cat.png"),
                    5,
                    &Shared::default(),
                )
            })
        })
        .collect();
    for run in runs {
        assert!(matches!(run.join(), Ok(Ok(_))));
    }
    assert_eq!(left_in(&dir), vec!["cat (2).png", "cat.png"]);
    for name in ["cat.png", "cat (2).png"] {
        assert_eq!(std::fs::read(dir.join(name)).unwrap_or_default(), b"meow!");
    }
    let _ = std::fs::remove_dir_all(&*dir);
}

#[test]
fn download_stop_download_leaves_one_whole_file_and_others_temporary_files_alone() {
    let dir = folder("again");
    // Another download of the same file, still writing.
    let theirs = crate::save_file::temp_in(&dir, CAT).expect("theirs");
    let stopped = Shared::default();
    stopped.stop.store(true, Ordering::Relaxed);
    let base = serving("200 OK", b"meow!", 2);
    let first = save(
        Some(&base),
        "/f?token=t",
        &dir,
        (CAT, "cat.png"),
        5,
        &stopped,
    );
    assert_eq!(first, Err(SaveFailure::Unreachable), "stopped");
    let again = save(
        Some(&base),
        "/f?token=t",
        &dir,
        (CAT, "cat.png"),
        5,
        &Shared::default(),
    );
    assert_eq!(
        again,
        Ok(dir.join("cat.png").to_string_lossy().into_owned())
    );
    assert!(theirs.path.exists(), "never removed what isn't its own");
    assert_eq!(left_in(&dir).len(), 2, "cat.png and theirs");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_write_is_the_device_s_not_the_download_s() {
    assert_eq!(failure(None, true), SaveFailure::Unwritable);
    assert_eq!(
        failure(Some(MediaErrorCode::NotFound), true),
        SaveFailure::Unwritable
    );
    assert_eq!(
        failure(Some(MediaErrorCode::NotFound), false),
        SaveFailure::Unavailable
    );
    assert_eq!(failure(None, false), SaveFailure::Unreachable);
}

#[test]
fn a_folder_that_is_not_known_gets_nothing() {
    let base = serving("200 OK", b"meow!", 1);
    let ended = save(
        Some(&base),
        "/f",
        Path::new(""),
        (CAT, "cat.png"),
        5,
        &Shared::default(),
    );
    assert_eq!(ended, Err(SaveFailure::Unwritable));
}
