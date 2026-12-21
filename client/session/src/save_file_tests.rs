//! Safe names, temporary files of one's own, placing without overwriting, the internet mark
//! and the sweep.

use super::*;

pub(crate) fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kizuna-savefile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_default();
    dir
}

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
fn a_name_is_made_safe_for_a_file() {
    assert_eq!(safe_name("report.pdf"), "report.pdf");
    assert_eq!(safe_name("../../etc/passwd"), "passwd");
    assert_eq!(safe_name("a\\b\\c.txt"), "c.txt");
    assert_eq!(safe_name(".hidden"), "hidden");
    assert_eq!(safe_name("a:b?.png"), "a_b_.png");
    assert_eq!(safe_name("  "), NAMELESS);
    assert_eq!(safe_name(""), NAMELESS);
    assert_eq!(safe_name(".."), NAMELESS);
    assert_eq!(safe_name("tab\there.txt"), "tabhere.txt", "controls go");
}

#[test]
fn hidden_reordering_characters_never_reach_the_disk() {
    assert_eq!(safe_name("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
    assert_eq!(safe_name("\u{2066}cat\u{2069}.png\u{200F}"), "cat.png");
}

#[test]
fn windows_device_names_and_trailing_dots_are_avoided() {
    assert_eq!(safe_name("CON"), "_CON");
    assert_eq!(safe_name("lpt1.txt"), "_lpt1.txt");
    assert_eq!(safe_name("nul .tar.gz"), "_nul .tar.gz");
    assert_eq!(safe_name("console.txt"), "console.txt");
    assert_eq!(safe_name("notes. . ."), "notes");
}

#[test]
fn a_long_name_is_cut_to_its_bytes_keeping_its_extension() {
    let long = format!("{}.pdf", "é".repeat(300));
    let safe = safe_name(&long);
    assert!(safe.len() <= NAME_BYTES_MAX, "{} bytes", safe.len());
    assert!(
        safe.ends_with("é.pdf"),
        "cut at a character, extension kept"
    );
    let temp = format!(
        "{TEMP_PREFIX}{}-{:016x}{TEMP_SUFFIX}",
        AttachmentId::from_u128(1),
        0
    );
    assert!(safe.len() + " (999)".len() < 255 && temp.len() < 255);
}

#[test]
fn a_taken_name_gets_a_number_and_nothing_is_overwritten() {
    let dir = folder("place");
    std::fs::write(dir.join("cat.png"), b"old").unwrap_or_default();
    let one = temp_in(&dir, AttachmentId::from_u128(1)).expect("a temporary file");
    std::fs::write(&one.path, b"new").unwrap_or_default();
    let placed = place(&one.path, &dir, "cat.png").expect("placed");
    assert_eq!(placed, dir.join("cat (2).png"));
    assert_eq!(
        std::fs::read(dir.join("cat.png")).unwrap_or_default(),
        b"old"
    );
    assert_eq!(std::fs::read(&placed).unwrap_or_default(), b"new");
    assert!(!one.path.exists(), "the temporary file is gone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_downloads_of_one_file_get_temporary_files_of_their_own() {
    let dir = folder("temps");
    let file = AttachmentId::from_u128(7);
    let a = temp_in(&dir, file).expect("one");
    let b = temp_in(&dir, file).expect("another");
    assert_ne!(a.path, b.path);
    std::fs::write(&a.path, b"aaa").unwrap_or_default();
    std::fs::write(&b.path, b"bbb").unwrap_or_default();
    let first = place(&a.path, &dir, "same.txt").expect("placed");
    let second = place(&b.path, &dir, "same.txt").expect("placed");
    assert_eq!(left_in(&dir), vec!["same (2).txt", "same.txt"]);
    assert_eq!(std::fs::read(first).unwrap_or_default(), b"aaa");
    assert_eq!(std::fs::read(second).unwrap_or_default(), b"bbb");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sweep_takes_only_old_temporary_files_of_ours() {
    let dir = folder("sweep");
    let old = temp_in(&dir, AttachmentId::from_u128(1)).expect("old");
    let fresh = temp_in(&dir, AttachmentId::from_u128(2)).expect("fresh");
    let long_ago = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
    old.file.set_modified(long_ago).unwrap_or_default();
    std::fs::write(dir.join(".other.part"), b"x").unwrap_or_default();
    std::fs::write(dir.join("report.pdf"), b"x").unwrap_or_default();
    std::fs::File::open(dir.join("report.pdf"))
        .and_then(|f| f.set_modified(long_ago))
        .unwrap_or_default();
    sweep(&dir, STALE_AFTER);
    assert!(!old.path.exists(), "a crash's");
    assert!(fresh.path.exists(), "one still writing");
    assert!(dir.join(".other.part").exists() && dir.join("report.pdf").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn a_download_is_marked_as_from_the_internet_naming_the_app() {
    let dir = folder("quarantine");
    let path = dir.join("tool.command");
    std::fs::write(&path, b"#!/bin/sh\n").unwrap_or_default();
    quarantine(&path).expect("marked");
    let shown = std::process::Command::new("/usr/bin/xattr")
        .args(["-p", "com.apple.quarantine"])
        .arg(&path)
        .output()
        .expect("xattr");
    let value = String::from_utf8_lossy(&shown.stdout);
    assert!(value.starts_with("0081;"), "{value}");
    assert!(value.contains(kizuna_build_info::app_name()), "{value}");
    let _ = std::fs::remove_dir_all(&dir);
}
