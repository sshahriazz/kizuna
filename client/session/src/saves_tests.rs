//! Downloads written whole or not at all, under a free name, never into each other.

use std::sync::Arc;

use super::*;
use crate::file_previews::fetch_server;
use crate::file_previews::kept_coming;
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

/// A Download that waits for a preview's copy, on a thread; its folder.
fn waiting(
    name: &str,
    base: &str,
    shared: &Arc<Shared>,
) -> (PathBuf, std::thread::JoinHandle<Ended>) {
    let dir = folder(name);
    let (into, base, shared) = (dir.clone(), base.to_owned(), Arc::clone(shared));
    let run = std::thread::spawn(move || {
        save(
            Some(&base),
            "/f?token=t",
            &into,
            (CAT, "cat.png"),
            5,
            &shared,
        )
    });
    (dir, run)
}

#[test]
fn stopped_while_it_waits_for_a_preview_s_copy_it_asks_the_server_nothing() {
    let files = fetch_server("200 OK", b"meow!", false);
    let (kept, _, coming) = kept_coming(folder("stop-wait-kept"), CAT, ("cat.png", 5), 0);
    let shared = Arc::new(Shared {
        kept: Some(kept),
        ..Shared::default()
    });
    let (dir, run) = waiting("stop-wait", &files.base, &shared);
    std::thread::sleep(Duration::from_millis(60));
    // Both are stopped at once: the preview's fetch was only for it.
    shared.stop.store(true, Ordering::Relaxed);
    coming.ended.store(true, Ordering::Release);
    assert!(matches!(run.join(), Ok(Err(SaveFailure::Unreachable))));
    assert_eq!(files.asked(), 0);
    assert!(left_in(&dir).is_empty(), "nothing left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn how_far_never_goes_back_as_it_takes_a_preview_s_copy() {
    let files = fetch_server("200 OK", b"meow!", false);
    let (kept, cache, coming) = kept_coming(folder("no-back-kept"), CAT, ("cat.png", 5), 4);
    let shared = Arc::new(Shared {
        kept: Some(kept),
        ..Shared::default()
    });
    let (dir, run) = waiting("no-back", &files.base, &shared);
    let mut told = vec![0];
    let mut landed = false;
    while !run.is_finished() {
        let got = shared.got.load(Ordering::Relaxed);
        told.push(got);
        if got == 4 && !landed {
            landed = true;
            let path = cache.path(CAT, "cat.png");
            std::fs::create_dir_all(path.parent().unwrap_or(&path)).unwrap_or_default();
            std::fs::write(&path, b"meow!").unwrap_or_default();
            coming.ended.store(true, Ordering::Release);
        }
    }
    assert!(matches!(run.join(), Ok(Ok(_))));
    told.push(shared.got.load(Ordering::Relaxed));
    assert!(told.is_sorted(), "{:?}", told.iter().max());
    assert_eq!(told.last(), Some(&5));
    assert_eq!(files.asked(), 0, "the copy, not the server");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The copy never came whole: the server is asked, and the bar waits where it was.
#[test]
fn a_copy_that_never_came_is_asked_of_the_server_and_the_bar_stays() {
    let files = fetch_server("200 OK", b"meow!", true);
    let (kept, _, coming) = kept_coming(folder("no-copy-kept"), CAT, ("cat.png", 5), 4);
    let shared = Arc::new(Shared {
        kept: Some(kept),
        ..Shared::default()
    });
    let (dir, run) = waiting("no-copy", &files.base, &shared);
    while shared.got.load(Ordering::Relaxed) < 4 {
        std::thread::yield_now();
    }
    coming.ended.store(true, Ordering::Release);
    while files.asked() == 0 {
        std::thread::yield_now();
    }
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(shared.got.load(Ordering::Relaxed), 4, "one byte in");
    files.release();
    assert!(matches!(run.join(), Ok(Ok(_))));
    assert_eq!(files.asked(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
