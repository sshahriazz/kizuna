//! `check` over real files: which crates are scanned, and which of their
//! files. The fixture's members get their `src/` trees in a temporary
//! directory.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::check;
use crate::boundaries::portable;
use crate::boundaries::workspace::{Workspace, parse};

/// A fresh temporary workspace root for `tag`.
fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("xtask-scan-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// The fixture with its workspace at `root`, patched by `patch`.
fn workspace(root: &Path, patch: impl FnOnce(&mut Value)) -> Workspace {
    let text = include_str!("../fixture.json").replace("\"/w", &format!("\"{}", root.display()));
    let mut meta: Value = serde_json::from_str(&text).unwrap();
    patch(&mut meta);
    parse(&meta).unwrap()
}

/// Problems of the portable check's shipped members, made relative and
/// sorted.
fn scan(root: &Path, ws: &Workspace) -> (Vec<String>, usize) {
    let shipped: BTreeSet<String> = portable::check(ws).1.shipped_members;
    let (problems, scanned) = check(ws, &shipped);
    let prefix = format!("{}/", root.display());
    let mut problems: Vec<String> = problems.iter().map(|p| p.replace(&prefix, "")).collect();
    problems.sort();
    (problems, scanned)
}

#[test]
fn the_module_tree_is_scanned_and_test_files_are_not() {
    let root = temp_root("tree");
    write(
        &root,
        &[
            (
                "client/core/src/lib.rs",
                "mod clock;\npub mod load_tests;\n#[cfg(test)]\nmod tests;\nmod nested {\n    \
                 mod deeper;\n}\n#[path = \"elsewhere/odd.rs\"]\nmod odd;\npub fn ok() {}\n",
            ),
            (
                "client/core/src/clock.rs",
                "mod sub;\npub fn a() { let _ = std::time::Instant::now(); }\n",
            ),
            ("client/core/src/clock/sub.rs", "use std::thread;\n"),
            (
                "client/core/src/load_tests.rs",
                "pub fn b() { std::time::SystemTime::now(); }\n",
            ),
            ("client/core/src/tests.rs", "fn t() { Instant::now(); }\n"),
            (
                "client/core/src/nested/deeper.rs",
                "pub fn c(d: Duration) { std::thread::sleep(d); }\n",
            ),
            (
                "client/core/src/elsewhere/odd.rs",
                "pub fn d(t: SystemTime) { t.elapsed(); }\n",
            ),
            ("client/core/src/orphan.rs", "fn o() { Instant::now(); }\n"),
            ("client/store/src/lib.rs", "mod missing;\n"),
            ("client/engine/src/lib.rs", "pub fn ok() {}\n"),
            ("client/protocol/src/lib.rs", "pub fn ok() {}\n"),
            ("client/view/src/lib.rs", "pub fn ok() {}\n"),
            ("client/rich-text/src/lib.rs", "fn broken( {\n"),
            (
                "client/host-native/src/lib.rs",
                "fn h() { Instant::now(); }\n",
            ),
        ],
    );
    let ws = workspace(&root, |_| {});
    let (problems, scanned) = scan(&root, &ws);
    let at: Vec<&str> = problems
        .iter()
        .map(|p| p.split(": ").next().unwrap())
        .collect();
    assert_eq!(
        at,
        [
            "client/core/src/clock.rs:2",
            "client/core/src/clock/sub.rs:1",
            "client/core/src/elsewhere/odd.rs:1",
            "client/core/src/load_tests.rs:1",
            "client/core/src/nested/deeper.rs:1",
            "client/rich-text/src/lib.rs",
            "client/store/src/lib.rs",
        ],
        "{problems:#?}"
    );
    assert!(problems[0].contains("`std::time::Instant::now` is a clock read in a portable crate"));
    assert!(problems[1].contains("`std::thread` is a thread"));
    assert!(problems[2].contains("`.elapsed()` is a clock read"));
    assert!(problems[5].contains("cannot be scanned"), "{}", problems[5]);
    assert!(
        problems[6].contains("`mod missing;` has no file (looked for client/store/src/missing.rs"),
        "{}",
        problems[6]
    );
    // lib, clock, sub, load_tests, deeper, odd; store's, engine's and
    // lib, clock, sub, load_tests, deeper, odd; store's, engine's,
    // protocol's and view's libs. Not tests.rs, orphan.rs, rich-text (it
    // does not parse) or host-native.
    assert_eq!(scanned, 10);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_workspace_crate_a_portable_crate_reaches_is_scanned_too() {
    let root = temp_root("reach");
    write(
        &root,
        &[
            ("client/core/src/lib.rs", "pub fn ok() {}\n"),
            ("client/store/src/lib.rs", "pub fn ok() {}\n"),
            ("client/engine/src/lib.rs", "pub fn ok() {}\n"),
            ("client/protocol/src/lib.rs", "pub fn ok() {}\n"),
            ("client/view/src/lib.rs", "pub fn ok() {}\n"),
            ("client/rich-text/src/lib.rs", "pub fn ok() {}\n"),
            (
                "client/host-native/src/lib.rs",
                "pub fn h() -> u64 { std::time::SystemTime::now(); 0 }\n",
            ),
        ],
    );
    let clean = workspace(&root, |_| {});
    assert!(scan(&root, &clean).0.is_empty());

    let ws = workspace(&root, |meta| {
        let host = meta["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "kizuna-client-host-native")
            .unwrap()["id"]
            .clone();
        let node = meta["resolve"]["nodes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|n| n["id"].as_str().unwrap().contains("#kizuna-rich-text@"))
            .unwrap();
        node["deps"].as_array_mut().unwrap().push(json!({
            "name": "kizuna_client_host_native", "pkg": host,
            "dep_kinds": [{ "kind": null, "target": null }]
        }));
    });
    let (problems, _) = scan(&root, &ws);
    let clock: Vec<&String> = problems
        .iter()
        .filter(|p| p.starts_with("client/host-native/src/lib.rs:1:"))
        .collect();
    assert_eq!(clock.len(), 1, "{problems:#?}");
    assert!(clock[0].contains("in kizuna-client-host-native, which a portable crate ships"));
    let _ = std::fs::remove_dir_all(&root);
}
