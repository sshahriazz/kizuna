//! `cargo metadata` in, a typed model of the workspace out.
//!
//! [`load`] runs cargo; [`parse`] is pure, so tests feed it a fixture. The
//! metadata is the full one (not `--no-deps`): the portable check walks the
//! resolved dependency graph. That puts every registry crate in `packages`,
//! so everything per-crate (layers, naming, the scans) iterates
//! [`Workspace::members`] only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::layers::Layer;

/// The workspace: its members, every package in the resolved graph, and
/// the graph's normal (shipped) edges. Package ids are opaque map keys.
#[derive(Debug)]
pub struct Workspace {
    pub root: PathBuf,
    /// Workspace members only, by package id.
    pub members: BTreeMap<String, Member>,
    /// Every package cargo resolved, by package id.
    pub packages: BTreeMap<String, Package>,
    /// Package id → the ids it depends on as a normal (non-dev, non-build)
    /// dependency, on any target.
    pub edges: BTreeMap<String, Vec<String>>,
}

/// A workspace member.
#[derive(Debug)]
pub struct Member {
    pub name: String,
    pub dir: PathBuf,
    /// The top directory under the workspace root (`client`, `modules`…).
    pub top: String,
    /// `None` when [`Member::top`] is not a known layer directory.
    pub layer: Option<Layer>,
    /// `[package.metadata.kizuna] portable`; `Err` when the table is malformed.
    pub marker: Result<bool, String>,
    /// The root files of its shipped targets (lib, bin): where the module
    /// tree the source scan walks starts.
    pub roots: Vec<PathBuf>,
}

/// Any package, member or registry crate.
#[derive(Debug)]
pub struct Package {
    pub name: String,
    /// Its manifest's dependency entries, as declared.
    pub declared: Vec<DeclaredDep>,
    /// Its `[features]` table.
    pub features: BTreeMap<String, Vec<String>>,
}

/// One dependency entry of a manifest. For `x.workspace = true` cargo has
/// already merged the workspace's features with the local ones.
#[derive(Debug)]
pub struct DeclaredDep {
    /// The package name (`gpui-pre`), never the rename (`gpui`).
    pub name: String,
    /// The key it goes by in this manifest (`gpui`), when renamed; what a
    /// feature's `gpui/x` names.
    pub rename: Option<String>,
    /// A `[dependencies]` entry (not dev, not build).
    pub normal: bool,
    pub features: Vec<String>,
    /// Whether it asks for the dependency's `default` feature.
    pub default_features: bool,
    /// Set for path dependencies (workspace crates).
    pub path: Option<PathBuf>,
}

/// Runs `cargo metadata` (full, resolved) and parses it. Not `--locked`:
/// a dependency just added (not built yet) must meet the rule's message,
/// not a lockfile error; cargo updates Cargo.lock as any build would.
pub fn load() -> Result<Workspace> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1"])
        .output()
        .context("running cargo metadata")?;
    if !out.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    parse(&serde_json::from_slice(&out.stdout)?)
}

/// The model of a `cargo metadata --format-version 1` document.
pub fn parse(meta: &Value) -> Result<Workspace> {
    let root = PathBuf::from(meta["workspace_root"].as_str().context("workspace_root")?);
    let member_ids: Vec<&str> = meta["workspace_members"]
        .as_array()
        .context("workspace_members")?
        .iter()
        .filter_map(Value::as_str)
        .collect();

    let mut packages = BTreeMap::new();
    let mut members = BTreeMap::new();
    for p in meta["packages"].as_array().context("packages")? {
        let id = p["id"].as_str().context("package id")?.to_owned();
        let name = p["name"].as_str().context("package name")?.to_owned();
        if member_ids.contains(&id.as_str()) {
            members.insert(id.clone(), member(&root, p, &name)?);
        }
        packages.insert(id, package(p, name));
    }

    let mut edges = BTreeMap::new();
    for node in meta["resolve"]["nodes"]
        .as_array()
        .context("resolve.nodes (cargo metadata without --no-deps)")?
    {
        let id = node["id"].as_str().context("node id")?.to_owned();
        let normal = node["deps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| {
                d["dep_kinds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|k| k["kind"].is_null())
            })
            .filter_map(|d| d["pkg"].as_str().map(str::to_owned))
            .collect();
        edges.insert(id, normal);
    }

    Ok(Workspace {
        root,
        members,
        packages,
        edges,
    })
}

fn member(root: &Path, p: &Value, name: &str) -> Result<Member> {
    let dir = Path::new(p["manifest_path"].as_str().context("manifest_path")?)
        .parent()
        .context("manifest dir")?
        .to_path_buf();
    let top = dir
        .strip_prefix(root)
        .ok()
        .and_then(|rel| rel.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Member {
        name: name.to_owned(),
        layer: Layer::from_dir(&top),
        top,
        dir,
        marker: marker(&p["metadata"]),
        roots: roots(p),
    })
}

/// The `src_path` of each target that ships: libraries and binaries, not
/// tests, benches, examples or build scripts.
fn roots(p: &Value) -> Vec<PathBuf> {
    const SHIPPED: [&str; 7] = [
        "lib",
        "rlib",
        "dylib",
        "cdylib",
        "staticlib",
        "proc-macro",
        "bin",
    ];
    p["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| {
            t["kind"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k.as_str().is_some_and(|k| SHIPPED.contains(&k)))
        })
        .filter_map(|t| t["src_path"].as_str().map(PathBuf::from))
        .collect()
}

fn package(p: &Value, name: String) -> Package {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let declared = p["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| DeclaredDep {
            name: d["name"].as_str().unwrap_or_default().to_owned(),
            rename: d["rename"].as_str().map(str::to_owned),
            normal: d["kind"].is_null(),
            features: strings(&d["features"]),
            default_features: d["uses_default_features"].as_bool().unwrap_or(true),
            path: d["path"].as_str().map(PathBuf::from),
        })
        .collect();
    let features = p["features"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), strings(v)))
        .collect();
    Package {
        name,
        declared,
        features,
    }
}

/// `[package.metadata.kizuna]`: absent means not portable; any key but
/// `portable`, or a `portable` that is not a bool, is an error (a typo must
/// not silently turn the guard off).
pub fn marker(metadata: &Value) -> Result<bool, String> {
    let kizuna = &metadata["kizuna"];
    if kizuna.is_null() {
        return Ok(false);
    }
    let table = kizuna
        .as_object()
        .ok_or_else(|| "must be a table".to_owned())?;
    if let Some(key) = table.keys().find(|k| *k != "portable") {
        return Err(format!("has an unknown key `{key}` (only `portable`)"));
    }
    match table.get("portable") {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(other) => Err(format!("portable must be true or false, not {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("fixture.json")).unwrap()
    }

    #[test]
    fn only_workspace_members_get_layers() {
        let ws = parse(&fixture()).unwrap();
        assert_eq!(ws.members.len(), 8);
        assert!(ws.packages.len() > ws.members.len());
        assert!(ws.members.values().all(|m| m.layer == Some(Layer::Client)));
        let (problems, crates, edges) = crate::boundaries::layers::check(&ws);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((crates, edges), (8, 10));
    }

    #[test]
    fn edges_keep_normal_dependencies_only() {
        let mut meta = fixture();
        let nodes = meta["resolve"]["nodes"].as_array_mut().unwrap();
        let core = nodes
            .iter_mut()
            .find(|n| n["id"].as_str().unwrap().contains("#kizuna-client-core@"))
            .unwrap();
        core["deps"].as_array_mut().unwrap().push(json!({
            "name": "keyring",
            "pkg": "registry+https://github.com/rust-lang/crates.io-index#keyring@3.6.3",
            "dep_kinds": [{ "kind": "dev", "target": null }, { "kind": "build", "target": null }]
        }));
        let ws = parse(&meta).unwrap();
        let (id, _) = ws
            .members
            .iter()
            .find(|(_, m)| m.name == "kizuna-client-core")
            .unwrap();
        assert_eq!(ws.edges[id].len(), 1, "only tokio: {:?}", ws.edges[id]);
    }

    #[test]
    fn the_marker_is_strict() {
        assert_eq!(marker(&Value::Null), Ok(false));
        assert_eq!(
            marker(&json!({ "docs.rs": { "all-features": true } })),
            Ok(false)
        );
        assert_eq!(marker(&json!({ "kizuna": {} })), Ok(false));
        assert_eq!(marker(&json!({ "kizuna": { "portable": true } })), Ok(true));
        assert_eq!(
            marker(&json!({ "kizuna": { "portable": false } })),
            Ok(false)
        );
        assert!(marker(&json!({ "kizuna": { "portable": "yes" } })).is_err());
        assert!(marker(&json!({ "kizuna": { "portabel": true } })).is_err());
        assert!(marker(&json!({ "kizuna": true })).is_err());
    }
}
