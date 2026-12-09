//! Which features one portable crate's build turns on, package by package.
//!
//! Cargo's resolved features are unified across the workspace, so they
//! cannot say what a portable crate alone asks for. This works it out
//! from the manifests instead, over the crate's closure (the unified edges,
//! a superset): a dependency entry asks its package for its `features`
//! (and `default`, unless `default-features = false`); a feature turned on
//! in a package turns on what its `[features]` entry lists: its own
//! features, and `key/f` or `key?/f` on the dependency `key` (a weak `?`
//! counts as strong: a superset again). Workspace members on the way count
//! with all their features on, so no feature combination slips through.

use std::collections::BTreeMap;

use super::name_of;
use crate::boundaries::workspace::Workspace;

/// (package id, feature) → the package that asked for it: for a feature
/// another package asked for directly, that package; for one a feature
/// table entry turned on, the package that asked for that entry.
pub type Enabled = BTreeMap<(String, String), String>;

/// The features turned on in `closure` (package id → parent, as
/// [`super::closure`] returns it).
#[must_use]
pub fn enabled(ws: &Workspace, closure: &BTreeMap<String, Option<String>>) -> Enabled {
    // (package, feature, asked by)
    let mut work: Vec<(String, String, String)> = Vec::new();
    for id in closure.keys() {
        let Some(p) = ws.packages.get(id) else {
            continue;
        };
        if ws.members.contains_key(id) {
            for f in p.features.keys() {
                work.push((id.clone(), f.clone(), id.clone()));
            }
        }
        for dep in p.declared.iter().filter(|d| d.normal) {
            for child in children(ws, id, &dep.name, closure) {
                if dep.default_features {
                    work.push((child.clone(), "default".to_owned(), id.clone()));
                }
                for f in &dep.features {
                    work.push((child.clone(), f.clone(), id.clone()));
                }
            }
        }
    }

    let mut on = Enabled::new();
    while let Some((package, feature, asker)) = work.pop() {
        let key = (package.clone(), feature.clone());
        if on.contains_key(&key) {
            continue;
        }
        on.insert(key, asker.clone());
        let Some(p) = ws.packages.get(&package) else {
            continue;
        };
        for entry in p.features.get(&feature).into_iter().flatten() {
            if entry.starts_with("dep:") {
                continue; // turns on an optional dependency: an edge already
            }
            let Some((dep_key, f)) = entry.split_once('/') else {
                work.push((package.clone(), entry.clone(), asker.clone()));
                continue;
            };
            let dep_key = dep_key.trim_end_matches('?');
            for dep in p
                .declared
                .iter()
                .filter(|d| d.normal && d.rename.as_deref().unwrap_or(&d.name) == dep_key)
            {
                for child in children(ws, &package, &dep.name, closure) {
                    work.push((child, f.to_owned(), package.clone()));
                }
            }
        }
    }
    on
}

/// The packages named `name` that `parent` has a normal edge to, inside
/// the closure.
fn children(
    ws: &Workspace,
    parent: &str,
    name: &str,
    closure: &BTreeMap<String, Option<String>>,
) -> Vec<String> {
    ws.edges
        .get(parent)
        .into_iter()
        .flatten()
        .filter(|c| closure.contains_key(*c) && name_of(ws, c) == name)
        .cloned()
        .collect()
}
