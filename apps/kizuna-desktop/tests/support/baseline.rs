//! The app's accessibility snapshots, as the Gallery keeps the kit's: `tests/a11y/<name>.txt`,
//! a window's tree as [`kizuna_ui_kit::a11y::Node::outline`] writes it. Checked in and reviewed
//! like code. `KIZUNA_UPDATE_A11Y=1` rewrites them instead of comparing.

use std::path::PathBuf;

/// Set (non-empty, not `0`) to rewrite the snapshots.
pub const UPDATE: &str = "KIZUNA_UPDATE_A11Y";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/a11y")
}

fn updating() -> bool {
    std::env::var_os(UPDATE).is_some_and(|v| !v.is_empty() && v != "0")
}

/// Compares `outline` with the snapshot `name` (or rewrites it when updating).
///
/// # Panics
/// When they differ, or the snapshot is missing.
pub fn check(name: &str, outline: &str) {
    let path = dir().join(format!("{name}.txt"));
    let outline = format!("{}\n", outline.trim_end());
    if updating() {
        std::fs::create_dir_all(dir()).expect("the snapshots' folder");
        std::fs::write(&path, &outline).expect("the snapshot written");
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{name}: no snapshot at {} (write it with {UPDATE}=1, then review it)",
            path.display()
        )
    });
    assert!(
        expected == outline,
        "{name}: the tree differs from {} (rewrite it with {UPDATE}=1 if the change is \
         meant)\n--- expected\n{expected}\n--- now\n{outline}",
        path.display()
    );
}
