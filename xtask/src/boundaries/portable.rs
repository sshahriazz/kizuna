//! Portable crates (ADR 038, docs/02-ARCHITECTURE.md §17): a crate marked
//! `[package.metadata.kizuna] portable = true` builds for wasm and mobile
//! hosts, so it ships no GPUI, sockets, threads, clock reads or keychain.
//! This module checks its dependencies; `source_scan` checks its code.
//!
//! **Transitively, through the resolved graph.** A direct-only check would
//! miss `store → core → X`, a portable crate on `client-host-native` (the
//! layer rule allows client → client) and third-party wrappers of a banned
//! crate. So the check walks `cargo metadata`'s `resolve` graph from each
//! portable crate, following normal edges only: dev-dependencies do not
//! ship, and build-dependencies run on the build host. Edges for every
//! target are followed (stricter, and right for wasm and mobile).
//!
//! **Tokio by the features each build turns on.** The resolve is unified
//! across the workspace: tokio's resolved features always include `rt` and
//! `net` (the server and host-native turn them on), and so tokio's own
//! `mio` and `socket2` are always reachable. So neither is banned by name;
//! instead [`features`] works out, per portable crate, which tokio
//! features its closure asks for (on dependency entries and through
//! feature tables, registry crates' included), and anything but `sync` is
//! refused: an allow-list, so a new Tokio feature fails closed. C4's wasm32
//! build of core is the per-crate proof on top.
//!
//! **Cost.** Unification can also turn on an optional dependency that only
//! another workspace crate wants, giving a false positive: restructure the
//! dependency, never weaken the rule. If that ever gets in the way, the
//! fallback is `cargo tree -p <crate> -e normal --target all -f '{p} {f}'`
//! per portable crate, which resolves features per package.

mod features;
mod lints;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use anyhow::{Context, Result};

use super::workspace::Workspace;

/// Packages a portable crate may not reach, by package name with `_` read
/// as `-`, and why. Package names, not dependency keys: the workspace
/// renames `gpui-pre` to `gpui`.
const BANNED: [(&str, &str); 12] = [
    ("gpui", "GPUI"),
    ("gpui-pre", "GPUI"),
    ("gpui-platform", "GPUI's platform layer"),
    ("gpui-pre-platform", "GPUI's platform layer"),
    ("tungstenite", "a WebSocket client (sockets)"),
    ("tokio-tungstenite", "a WebSocket client (sockets)"),
    ("ureq", "an HTTP client (sockets)"),
    ("reqwest", "an HTTP client (sockets)"),
    ("keyring", "the OS keychain"),
    ("rusqlite", "SQLite (file I/O)"),
    ("rustls", "TLS (sockets)"),
    ("tokio-rustls", "TLS (sockets)"),
];

/// The Tokio features a portable crate may ask for: channels and locks
/// (`sync`), and `default` (empty). Everything else is a runtime, timers,
/// sockets or OS I/O; a feature added here needs its reason.
const TOKIO_ALLOWED: [&str; 2] = ["default", "sync"];

/// The floor (ADR 038): these crates exist and carry the mark, so dropping
/// `portable = true` cannot silently turn the guard off.
const ADR_038_PORTABLE: [&str; 6] = [
    "kizuna-client-core",
    "kizuna-client-engine",
    "kizuna-client-protocol",
    "kizuna-client-store",
    "kizuna-client-view",
    "kizuna-rich-text",
];

const RULE: &str =
    "portable crates have no GPUI, sockets, threads, clock reads or keychain (ADR 038)";

/// Why a package is banned from portable crates, if it is.
#[must_use]
pub fn banned(package: &str) -> Option<&'static str> {
    let name = package.replace('_', "-");
    BANNED.iter().find(|(b, _)| *b == name).map(|(_, why)| *why)
}

/// The portable crates' names, sorted, as `cargo xtask
/// check-portable-targets` builds them; an error naming every malformed
/// marker (a typo must not drop a crate from the build).
pub fn names(ws: &Workspace) -> Result<Vec<String>, Vec<String>> {
    let mut names = Vec::new();
    let mut malformed = Vec::new();
    for m in ws.members.values() {
        match &m.marker {
            Ok(true) => names.push(m.name.clone()),
            Ok(false) => {}
            Err(err) => malformed.push(format!("{}: [package.metadata.kizuna] {err}", m.name)),
        }
    }
    if !malformed.is_empty() {
        return Err(malformed);
    }
    names.sort();
    Ok(names)
}

/// Each portable crate's `[lints]` against `[workspace.lints]`: the
/// workspace's, plus the strict ones at `forbid`, never lowered ([`lints`]).
pub fn lint_problems(ws: &Workspace) -> Result<Vec<String>> {
    let read = |path: std::path::PathBuf| -> Result<toml::Table> {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        text.parse()
            .with_context(|| format!("parsing {}", path.display()))
    };
    let root = read(ws.root.join("Cargo.toml"))?;
    let workspace = root
        .get("workspace")
        .and_then(|w| w.get("lints"))
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let mut problems = Vec::new();
    for m in ws.members.values().filter(|m| m.marker == Ok(true)) {
        let manifest = read(m.dir.join("Cargo.toml"))?;
        let local = manifest.get("lints").and_then(toml::Value::as_table);
        problems.extend(lints::problems(&m.name, &workspace, local));
    }
    Ok(problems)
}

/// What the portable check looked at.
pub struct PortableCounts {
    /// The portable crates, by name.
    pub crates: Vec<String>,
    /// Distinct packages their normal dependencies reach.
    pub dependencies: usize,
    /// Every workspace member whose code ships in a portable crate: the
    /// portable crates and the members they reach (ids). `source_scan`
    /// scans them all.
    pub shipped_members: BTreeSet<String>,
}

/// The marker, the floor, and each portable crate's dependency closure.
pub fn check(ws: &Workspace) -> (Vec<String>, PortableCounts) {
    let mut problems = Vec::new();
    for m in ws.members.values() {
        if let Err(err) = &m.marker {
            problems.push(format!("{}: [package.metadata.kizuna] {err}", m.name));
        }
    }
    let portable: Vec<(&String, &String)> = ws
        .members
        .iter()
        .filter(|(_, m)| m.marker == Ok(true))
        .map(|(id, m)| (id, &m.name))
        .collect();
    for name in ADR_038_PORTABLE {
        if !portable.iter().any(|(_, n)| *n == name) {
            problems.push(format!(
                "{name}: must exist and carry `[package.metadata.kizuna] portable = true` \
                 (ADR 038 names it portable)"
            ));
        }
    }

    let mut reached = BTreeSet::new();
    let mut shipped_members = BTreeSet::new();
    for (id, name) in &portable {
        let parents = closure(ws, id, name, &mut problems);
        reached.extend(parents.keys().filter(|p| p != id).cloned());
        shipped_members.extend(
            parents
                .keys()
                .filter(|p| ws.members.contains_key(*p))
                .cloned(),
        );
        tokio_features(ws, name, &parents, &mut problems);
    }
    let counts = PortableCounts {
        crates: portable.iter().map(|(_, n)| (*n).clone()).collect(),
        dependencies: reached.len(),
        shipped_members,
    };
    (problems, counts)
}

/// Breadth-first over normal edges from `root`: every package reached,
/// with the package it was first reached from (the shortest path). A
/// banned package is reported once, and not descended into.
fn closure(
    ws: &Workspace,
    root: &str,
    root_name: &str,
    problems: &mut Vec<String>,
) -> BTreeMap<String, Option<String>> {
    let mut parents = BTreeMap::from([(root.to_owned(), None)]);
    let mut queue = VecDeque::from([root.to_owned()]);
    while let Some(at) = queue.pop_front() {
        for next in ws.edges.get(&at).into_iter().flatten() {
            if parents.contains_key(next) {
                continue;
            }
            parents.insert(next.clone(), Some(at.clone()));
            let next_name = name_of(ws, next);
            if let Some(why) = banned(next_name) {
                problems.push(format!(
                    "{}: {why}; {RULE}",
                    path(ws, root_name, next, &parents)
                ));
                continue;
            }
            queue.push_back(next.clone());
        }
    }
    parents
}

/// Tokio features outside [`TOKIO_ALLOWED`] that `root`'s closure turns
/// on, reported once per package that asks for them.
fn tokio_features(
    ws: &Workspace,
    root_name: &str,
    parents: &BTreeMap<String, Option<String>>,
    problems: &mut Vec<String>,
) {
    let mut by_asker: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let on = features::enabled(ws, parents);
    for ((package, feature), asker) in &on {
        if name_of(ws, package) == "tokio" && !TOKIO_ALLOWED.contains(&feature.as_str()) {
            by_asker.entry(asker).or_default().insert(feature);
        }
    }
    for (asker, refused) in by_asker {
        let refused: Vec<String> = refused.iter().map(|f| format!("`{f}`")).collect();
        problems.push(format!(
            "{}: tokio with {}: a runtime, timers, sockets or OS I/O; portable crates \
             take Tokio's `sync` only (ADR 038)",
            path(ws, root_name, asker, parents),
            refused.join(", ")
        ));
    }
}

/// `root (portable) → a → b`, following parent pointers back from `to`.
fn path(
    ws: &Workspace,
    root_name: &str,
    to: &str,
    parents: &BTreeMap<String, Option<String>>,
) -> String {
    let mut names = Vec::new();
    let mut at = Some(to.to_owned());
    while let Some(id) = at {
        let parent = parents.get(&id).cloned().flatten();
        if parent.is_some() {
            names.push(name_of(ws, &id).to_owned());
        }
        at = parent;
    }
    names.reverse();
    std::iter::once(format!("{root_name} (portable)"))
        .chain(names)
        .collect::<Vec<_>>()
        .join(" → ")
}

fn name_of<'a>(ws: &'a Workspace, id: &'a str) -> &'a str {
    ws.packages.get(id).map_or(id, |p| p.name.as_str())
}

#[cfg(test)]
mod tests;
