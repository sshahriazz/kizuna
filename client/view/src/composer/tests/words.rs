//! The composer's words.

use super::super::words::{
    kind, placeholder, progress, read_only, ready, remove, replying_to, size, slow, slow_spoken,
    tile_spoken, uploading,
};

#[test]
fn the_placeholder_names_the_channel() {
    assert_eq!(placeholder(Some("design")), "Message #design");
    assert_eq!(placeholder(None), "Message");
}

#[test]
fn the_read_only_strip_names_the_channel() {
    assert_eq!(
        read_only(Some("deploys")),
        "You can read #deploys but not post."
    );
    assert_eq!(
        read_only(None),
        "You can read this conversation but not post."
    );
}

#[test]
fn modes_and_slow_mode_read_as_docs_04_writes_them() {
    assert_eq!(replying_to("Aiko Tanaka"), "Replying to Aiko Tanaka");
    assert_eq!(slow(12), "12 s");
    assert_eq!(
        slow_spoken(12),
        "Slow mode is on. You can send again in 12 s."
    );
}

#[test]
fn sizes_read_in_their_unit() {
    assert_eq!(size(4_800_000), "4.8 MB");
    assert_eq!(size(2_449_999), "2.4 MB");
    assert_eq!(size(2_450_000), "2.5 MB");
    assert_eq!(size(340_400), "340 KB");
    assert_eq!(size(999), "999 B");
    assert_eq!(size(0), "0 B");
    assert!(size(u64::MAX).ends_with(" MB"));
}

#[test]
fn progress_reads_in_the_whole_files_unit() {
    assert_eq!(progress(1_200_000, 4_800_000), "1.2 of 4.8 MB");
    assert_eq!(progress(0, 4_800_000), "0.0 of 4.8 MB");
    assert_eq!(progress(120_000, 340_000), "120 of 340 KB");
    // Never more than the whole.
    assert_eq!(progress(9_000_000, 4_800_000), "4.8 of 4.8 MB");
}

#[test]
fn a_file_in_reads_its_kind_and_size() {
    assert_eq!(ready("brief.pdf", 2_400_000), "PDF · 2.4 MB");
    assert_eq!(ready("Makefile", 1_200), "1 KB");
    assert_eq!(kind(".env"), None);
    assert_eq!(kind("a."), None);
    assert_eq!(kind("photo.JPEG"), Some("JPEG".into()));
    assert_eq!(kind("notes.tar.gz"), Some("GZ".into()));
}

#[test]
fn a_tile_names_its_file() {
    assert_eq!(remove("design.fig"), "Remove design.fig");
    assert_eq!(uploading("design.fig"), "Uploading design.fig");
    assert_eq!(
        tile_spoken("design.fig", "1.2 of 4.8 MB"),
        "design.fig, 1.2 of 4.8 MB"
    );
}
