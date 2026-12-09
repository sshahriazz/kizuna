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
//! **Tokio by declared features.** The resolve is unified across the
//! workspace: tokio's resolved features always include `rt` and `net`
//! (the server and host-native turn them on), and so tokio's own `mio` and
//! `socket2` are always reachable. So neither is banned by name; instead
//! every package on the way declares the tokio features it asks for, and
//! `rt`, `rt-multi-thread`, `net` or `full` there is refused. C4's wasm32
//! build of core is the per-crate proof on top.
//!
//! **Cost.** Unification can also turn on an optional dependency that only
//! another workspace crate wants, giving a false positive: restructure the
//! dependency, never weaken the rule. If that ever gets in the way, the
//! fallback is `cargo tree -p <crate> -e normal --target all -f '{p} {f}'`
//! per portable crate, which resolves features per package.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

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

/// Tokio features that mean a runtime (threads, a clock) or sockets;
/// `full` implies them all.
const TOKIO_FORBIDDEN: [&str; 4] = ["rt", "rt-multi-thread", "net", "full"];

/// The floor (ADR 038): these crates exist and carry the mark, so dropping
/// `portable = true` cannot silently turn the guard off.
const ADR_038_PORTABLE: [&str; 3] = [
    "kizuna-client-core",
    "kizuna-client-store",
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

/// What the portable check looked at.
pub struct PortableCounts {
    /// The portable crates, by name.
    pub crates: Vec<String>,
    /// Distinct packages their normal dependencies reach.
    pub dependencies: usize,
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
    for (id, name) in &portable {
        let parents = closure(ws, id, name, &mut problems);
        reached.extend(parents.keys().filter(|p| p != id).cloned());
        for package in parents.keys() {
            tokio_features(ws, name, package, &parents, &mut problems);
        }
    }
    let counts = PortableCounts {
        crates: portable.iter().map(|(_, n)| (*n).clone()).collect(),
        dependencies: reached.len(),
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

/// Tokio asked for with a runtime or sockets by `package`, on the way from
/// a portable crate: on a dependency entry that is in the resolved graph
/// (an inactive optional entry is not), or, for a workspace crate, in a
/// feature (`tokio/net`, `tokio?/rt`).
fn tokio_features(
    ws: &Workspace,
    root_name: &str,
    package: &str,
    parents: &BTreeMap<String, Option<String>>,
    problems: &mut Vec<String>,
) {
    let Some(p) = ws.packages.get(package) else {
        return;
    };
    if banned(&p.name).is_some() {
        return; // reported as banned already
    }
    let uses_tokio = ws
        .edges
        .get(package)
        .into_iter()
        .flatten()
        .any(|d| name_of(ws, d) == "tokio");
    let mut asked: BTreeSet<&str> = BTreeSet::new();
    if uses_tokio {
        for dep in p.declared.iter().filter(|d| d.normal && d.name == "tokio") {
            asked.extend(dep.features.iter().map(String::as_str));
        }
    }
    if ws.members.contains_key(package) {
        for enables in p.features.values().flatten() {
            if let Some(f) = enables
                .strip_prefix("tokio/")
                .or_else(|| enables.strip_prefix("tokio?/"))
            {
                asked.insert(f);
            }
        }
    }
    let forbidden: Vec<String> = asked
        .into_iter()
        .filter(|f| TOKIO_FORBIDDEN.contains(f))
        .map(|f| format!("`{f}`"))
        .collect();
    if !forbidden.is_empty() {
        problems.push(format!(
            "{}: tokio with {}: a runtime and sockets; portable crates take Tokio's `sync` \
             only (ADR 038)",
            path(ws, root_name, package, parents),
            forbidden.join(", ")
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
