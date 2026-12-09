//! Code that ships in a portable crate reads no clock and starts no thread
//! (ADR 038): `now` comes from the caller and threads belong to the host.
//! It names no `Instant` either, even as a type (C6): portable time is
//! `kizuna_client_core::time::Moment`, and the hosts convert.
//!
//! **What is scanned: exactly the code that ships.** Every workspace crate
//! in a portable crate's normal closure (the portable crates and the
//! workspace crates they depend on, e.g. the contracts), from the root
//! file of each lib and bin target, following `mod x;` declarations the
//! way rustc does (`x.rs`, `x/mod.rs`, `#[path]`, inline modules). Test
//! code is cut first ([`strip`]): a `#[cfg(test)] mod tests;` is never
//! followed, so a test file is skipped by being test code, not by its
//! name. Tests, benches, examples and `build.rs` are not module-tree code
//! and are not scanned.
//!
//! **By syntax** (`syn`), so strings, comments, char literals and odd
//! formatting cannot hide code or end a skipped item early; [`find`] says
//! what is refused. The scan fails closed: a file that does not parse, or
//! a `mod x;` whose file is missing, is a problem, never a skip.

mod find;
pub(super) mod strip;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use syn::ext::IdentExt;
use syn::{File, Item, ItemMod, Lit};

use super::workspace::{Member, Workspace};
pub(super) use find::Aliases;

/// One file of a crate's module tree, parsed and test-stripped.
pub(super) struct Parsed {
    pub path: PathBuf,
    pub file: File,
}

/// Scans the code each member in `shipped` (ids) ships; returns the
/// problems and the number of files scanned.
#[must_use]
pub fn check(ws: &Workspace, shipped: &BTreeSet<String>) -> (Vec<String>, usize) {
    let mut problems = Vec::new();
    let mut scanned = 0;
    for m in shipped.iter().filter_map(|id| ws.members.get(id)) {
        let shown = |p: &Path| p.strip_prefix(&ws.root).unwrap_or(p).display().to_string();
        let files = module_tree(m, &shown, &mut problems);
        scanned += files.len();
        let aliases = Aliases::collect(files.iter().map(|p| &p.file));
        let whose = if m.marker == Ok(true) {
            "a portable crate".to_owned()
        } else {
            format!("{}, which a portable crate ships", m.name)
        };
        for parsed in &files {
            for f in find::findings(&parsed.file, &aliases) {
                problems.push(format!(
                    "{}:{}: `{}` is {} in {whose}; take `now` from the caller / leave \
                     threads to the host (ADR 038)",
                    shown(&parsed.path),
                    f.line,
                    f.written,
                    f.what
                ));
            }
        }
    }
    (problems, scanned)
}

/// The clock reads, `Instant`s and threads in one file's non-test code, on its own
/// (no other file's aliases); `Err` if it does not parse.
#[cfg(test)]
fn findings_in(source: &str) -> syn::Result<Vec<find::Finding>> {
    let mut file = syn::parse_file(source)?;
    if !strip::strip(&mut file) {
        return Ok(Vec::new());
    }
    Ok(find::findings(&file, &Aliases::collect([&file])))
}

/// Every non-test file in `member`'s module tree, from its target roots
/// (the v2 UI bans scan the same tree).
pub(super) fn module_tree(
    member: &Member,
    shown: &dyn Fn(&Path) -> String,
    problems: &mut Vec<String>,
) -> Vec<Parsed> {
    if member.roots.is_empty() {
        problems.push(format!(
            "{}: no lib or bin target, so no code to scan",
            member.name
        ));
    }
    // (file, the directory its `mod x;` declarations resolve against)
    let mut queue: Vec<(PathBuf, PathBuf)> = member
        .roots
        .iter()
        .map(|r| {
            (
                r.clone(),
                r.parent().map(Path::to_path_buf).unwrap_or_default(),
            )
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    while let Some((path, dir)) = queue.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| syn::parse_file(&text).map_err(|e| e.to_string()));
        let mut file = match parsed {
            Ok(file) => file,
            Err(e) => {
                problems.push(format!(
                    "{}: cannot be scanned ({e}); the scan fails closed",
                    shown(&path)
                ));
                continue;
            }
        };
        if !strip::strip(&mut file) {
            continue; // `#![cfg(test)]`
        }
        let file_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        modules(
            &file.items,
            &dir,
            &file_dir,
            false,
            &mut |decl, candidates| match candidates.iter().find(|(f, _)| f.is_file()) {
                Some(found) => queue.push(found.clone()),
                None => problems.push(format!(
                    "{}: `mod {decl};` has no file (looked for {}); the scan fails closed",
                    shown(&path),
                    candidates
                        .iter()
                        .map(|(f, _)| shown(f))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            },
        );
        out.push(Parsed { path, file });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Calls `found(name, candidates)` for each out-of-line `mod name;` in
/// `items`: the files it may live in, each with the directory its own
/// modules resolve against. `dir` is where `items`' modules resolve;
/// `file_dir` is the file's directory (for a top-level `#[path]`).
fn modules(
    items: &[Item],
    dir: &Path,
    file_dir: &Path,
    inline: bool,
    found: &mut dyn FnMut(String, Vec<(PathBuf, PathBuf)>),
) {
    for item in items {
        let Item::Mod(m) = item else {
            continue;
        };
        let name = m.ident.unraw().to_string();
        let path_attr = path_attr(m);
        match &m.content {
            Some((_, inner)) => {
                let sub = dir.join(path_attr.as_deref().unwrap_or(&name));
                modules(inner, &sub, file_dir, true, found);
            }
            None => {
                let candidates = match path_attr {
                    Some(p) => {
                        let file = if inline { dir } else { file_dir }.join(p);
                        let own = file.parent().map(Path::to_path_buf).unwrap_or_default();
                        vec![(file, own)]
                    }
                    None => vec![
                        (dir.join(format!("{name}.rs")), dir.join(&name)),
                        (dir.join(&name).join("mod.rs"), dir.join(&name)),
                    ],
                };
                found(name, candidates);
            }
        }
    }
}

/// `#[path = "…"]` on a module.
fn path_attr(m: &ItemMod) -> Option<String> {
    m.attrs.iter().find_map(|a| {
        let nv = a.meta.require_name_value().ok()?;
        if !a.path().is_ident("path") {
            return None;
        }
        match &nv.value {
            syn::Expr::Lit(lit) => match &lit.lit {
                Lit::Str(s) => Some(s.value()),
                _ => None,
            },
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tree_tests;
