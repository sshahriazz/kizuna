//! `check` over real files: which crates are v2, the line limit, the
//! allow-list, and that test code is not scanned.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Allowed, Rule, check};
use crate::boundaries::layers::Layer;
use crate::boundaries::workspace::{Member, Workspace};

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("xtask-v2-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn write(root: &Path, files: &[(&str, String)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// A workspace at `root` with a library crate in each of `dirs`.
fn workspace(root: &Path, dirs: &[&str]) -> Workspace {
    let members = dirs
        .iter()
        .map(|d| {
            let dir = root.join(d);
            let top = d.split('/').next().unwrap().to_owned();
            let member = Member {
                name: format!("kizuna-{}", d.rsplit('/').next().unwrap()),
                layer: Layer::from_dir(&top),
                top,
                roots: vec![dir.join("src/lib.rs")],
                dir,
                marker: Ok(false),
            };
            ((*d).to_owned(), member)
        })
        .collect();
    Workspace {
        root: root.to_path_buf(),
        members,
        packages: BTreeMap::new(),
        edges: BTreeMap::new(),
    }
}

fn run(root: &Path, ws: &Workspace, allowed: &[Allowed]) -> Vec<String> {
    let (problems, _) = check(ws, allowed).unwrap();
    let prefix = format!("{}/", root.display());
    let mut problems: Vec<String> = problems.iter().map(|p| p.replace(&prefix, "")).collect();
    problems.sort();
    problems
}

#[test]
fn v2_crates_are_checked_and_others_are_not() {
    let root = temp_root("crates");
    let raw = "pub fn f() { div().w(px(8.)); }\n".to_owned();
    write(
        &root,
        &[
            ("features/chat/src/lib.rs", format!("mod row;\n{raw}")),
            (
                "features/chat/src/row.rs",
                "#[cfg(test)]\nmod tests { fn t() { px(8.); } }\n".to_owned(),
            ),
            ("features/chat/tests/long.rs", "\n".repeat(501)),
            ("client/core/src/lib.rs", raw.clone()),
            ("client/ui-kit/src/lib.rs", format!("pub mod theme;\n{raw}")),
            ("client/ui-kit/src/theme/mod.rs", raw),
        ],
    );
    let ws = workspace(&root, &["features/chat", "client/core", "client/ui-kit"]);
    let (_, counts) = check(&ws, &[]).unwrap();
    assert_eq!(counts.crates.len(), 2);
    assert_eq!(counts.scanned, 4);
    assert_eq!(
        run(&root, &ws, &[]),
        vec![
            "client/ui-kit/src/lib.rs:2: `px(8.)`: a raw size, colour or duration; read it \
             from the theme (cx.theme()), whose values come from the tokens"
                .to_owned(),
            "features/chat/src/lib.rs:2: `px(8.)`: a raw size, colour or duration; read it \
             from the theme (cx.theme()), whose values come from the tokens"
                .to_owned(),
            "features/chat/tests/long.rs: 501 lines; v2 files stay ≤ 500 (split it into \
             focused modules)"
                .to_owned(),
        ]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_allow_list_excuses_its_entries_and_refuses_stale_ones() {
    let root = temp_root("allow");
    write(
        &root,
        &[(
            "features/chat/src/lib.rs",
            "pub fn f() { div().w(px(8.)); }\n".to_owned(),
        )],
    );
    let ws = workspace(&root, &["features/chat"]);
    let entry = |written| Allowed {
        file: "features/chat/src/lib.rs",
        rule: Rule::RawValue,
        written,
        why: "a probe",
    };
    assert!(run(&root, &ws, &[entry("px(8.)")]).is_empty());
    let stale = run(&root, &ws, &[entry("px(8.)"), entry("px(9.)")]);
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(stale[0].contains("`px(9.)`") && stale[0].contains("matches nothing"));
    let _ = std::fs::remove_dir_all(&root);
}
