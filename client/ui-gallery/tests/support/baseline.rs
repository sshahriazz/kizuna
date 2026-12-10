//! The accessibility snapshots: one text file per registered component,
//! `tests/a11y/<component>.txt` (and `open/<component>.txt` for an overlay its preview opens), its preview's tree as [`kizuna_ui_kit::a11y::Node::outline`]
//! writes it (role, name, states, focusable; one line per node). Checked in and reviewed like
//! code: a change to a role, a name or a state shows up in the diff.
//!
//! `KIZUNA_UPDATE_A11Y=1` (`just a11y-accept`) rewrites them instead of comparing, as
//! `KIZUNA_UPDATE_TOKENS` does for the kit's generated tokens.

use std::path::PathBuf;

/// Set (non-empty) to rewrite the snapshots.
pub const UPDATE: &str = "KIZUNA_UPDATE_A11Y";

/// Where the snapshots live.
pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/a11y")
}

fn updating() -> bool {
    std::env::var_os(UPDATE).is_some_and(|v| !v.is_empty() && v != "0")
}

/// Compares `outline` with the snapshot `name` (or rewrites it when updating).
///
/// # Errors
/// What differs, or that the snapshot is missing.
pub fn check(name: &str, outline: &str) -> Result<(), String> {
    let path = dir().join(format!("{name}.txt"));
    let outline = format!("{}\n", outline.trim_end());
    if updating() {
        std::fs::create_dir_all(path.parent().unwrap_or(&dir()))
            .and_then(|()| std::fs::write(&path, &outline))
            .map_err(|e| format!("{name}: writing {}: {e}", path.display()))?;
        println!("updated {}", path.display());
        return Ok(());
    }
    match std::fs::read_to_string(&path) {
        Ok(expected) if expected == outline => Ok(()),
        Ok(expected) => Err(format!(
            "{name}: the tree differs from {} (rewrite it with {UPDATE}=1 if the change is \
             meant)\n{}",
            path.display(),
            diff(&expected, &outline)
        )),
        Err(_) => Err(format!(
            "{name}: no snapshot at {} (write it with {UPDATE}=1, then review it)",
            path.display()
        )),
    }
}

/// Snapshots whose component is gone: each a problem (or removed, when updating).
pub fn orphans(names: &[String]) -> Vec<String> {
    let Ok(files) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for file in files.flatten() {
        let path = file.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if path.extension().is_some_and(|e| e == "txt") && !names.iter().any(|n| n == stem) {
            if updating() {
                let _ = std::fs::remove_file(&path);
                println!("removed {}", path.display());
            } else {
                found.push(format!(
                    "{}: a snapshot without a registered component (remove it, or run with \
                     {UPDATE}=1)",
                    path.display()
                ));
            }
        }
    }
    found
}

/// The first lines that differ, with context.
pub fn diff(expected: &str, actual: &str) -> String {
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let first = e
        .iter()
        .zip(&a)
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| e.len().min(a.len()));
    let from = first.saturating_sub(2);
    let mut out = format!("  first difference at line {}:\n", first + 1);
    for line in e.iter().skip(from).take(6) {
        out.push_str(&format!("  - {line}\n"));
    }
    for line in a.iter().skip(from).take(6) {
        out.push_str(&format!("  + {line}\n"));
    }
    out
}
