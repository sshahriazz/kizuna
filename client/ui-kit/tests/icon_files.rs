//! The kit's icon files (docs/04 §8.5), in plain Rust (no window):
//!
//! 1. every file is Phosphor's shape: `viewBox="0 0 256 256"`, `fill="currentColor"`, no stroke
//!    anywhere, only plain paths (duotone: two, the first at opacity 0.2);
//! 2. every file matches its SHA-256 in `assets/icons/manifest.json`; an upstream file's hash is
//!    the upstream hash the design's manifest records, and our own drawing (`add-reaction`) is
//!    `draw_icons.py`'s output, byte for byte;
//! 3. every icon has a file in every weight the kit ships (`shared.icons.ships`), nothing else
//!    is in the folder or embedded, the README's list is `Icon::ALL`, and the licence is
//!    Phosphor's.
//!
//! `docs/design/kit_icons.py` writes the folder; rerun it when the design's icons change.

mod icon_support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kizuna_ui_kit::icon::{Assets, Icon, IconWeight, LICENCE, SHIPPED};
use serde_json::Value;

const ROOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\" \
                    fill=\"currentColor\">";

fn kit_icons() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons")
}

fn design_icons() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/identity/src/icons")
}

fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn manifest() -> Value {
    json(&kit_icons().join("manifest.json"))
}

fn weight(id: &str) -> IconWeight {
    SHIPPED
        .into_iter()
        .find(|w| w.id() == id)
        .unwrap_or_else(|| panic!("{id} is not a shipped weight"))
}

/// Every `<weight>/<name>.svg` in the folder.
fn files_on_disk() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(kit_icons())
        .expect("assets/icons")
        .flatten()
    {
        if !entry.path().is_dir() {
            continue;
        }
        let folder = entry.file_name().to_string_lossy().into_owned();
        for file in std::fs::read_dir(entry.path())
            .expect("a weight folder")
            .flatten()
        {
            found.insert(format!("{folder}/{}", file.file_name().to_string_lossy()));
        }
    }
    found
}

/// What is wrong with the shape of `svg` in `weight`.
fn shape(svg: &str, weight: IconWeight) -> Option<String> {
    let body = svg.trim_end();
    if !body.starts_with(ROOT) || !body.ends_with("</svg>") {
        return Some("the root is not Phosphor's (viewBox 0 0 256 256, fill currentColor)".into());
    }
    if svg.contains("stroke") {
        return Some("a stroke attribute".into());
    }
    let paths = body.matches("<path d=\"").count();
    let tags = body.matches('<').count();
    if tags != paths + 2 || body.matches("/>").count() != paths {
        return Some("something other than plain paths".into());
    }
    let tone = body.matches(" opacity=\"0.2\"").count();
    let opacities = body.matches("opacity").count();
    let first_toned = body
        .split("<path ")
        .nth(1)
        .is_some_and(|first| first.contains("opacity=\"0.2\""));
    let ok = if weight == IconWeight::Duotone {
        paths == 2 && tone == 1 && opacities == 1 && first_toned
    } else {
        paths == 1 && opacities == 0
    };
    (!ok).then(|| {
        format!(
            "{weight:?} is not {}",
            match weight {
                IconWeight::Duotone => "two paths with the first at opacity 0.2",
                _ => "one path without opacity",
            }
        )
    })
}

#[test]
fn the_hash_is_sha_256() {
    icon_support::self_check();
}

#[test]
fn the_shipped_weights_are_the_tokens_and_the_manifests() {
    let tokens =
        json(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/design-tokens.json"));
    let ids: Vec<&str> = SHIPPED.iter().map(|w| w.id()).collect();
    let ships: Vec<&str> = tokens["shared"]["icons"]["ships"]["weights"]
        .as_array()
        .expect("ships.weights")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(
        ids, ships,
        "SHIPPED is design-tokens.json's shared.icons.ships"
    );
    let m = manifest();
    let listed: Vec<&str> = m["weights"]
        .as_array()
        .expect("manifest weights")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(ids, listed, "the kit's manifest");
    assert_eq!(m["library"]["version"], "2.1.1");
    assert_eq!(m["library"]["licence"], "MIT");
}

#[test]
fn every_file_is_phosphors_shape_and_matches_its_hash_and_upstream() {
    let m = manifest();
    let upstream = json(&design_icons().join("manifest.json"));
    let upstream = &upstream["phosphor"]["files"];
    let files = m["files"].as_object().expect("manifest files");
    let mut problems = Vec::new();
    for (rel, entry) in files {
        let (w, file) = rel.split_once('/').expect("<weight>/<name>.svg");
        let weight = weight(w);
        let name = file.strip_suffix(".svg").expect(".svg");
        let Some(icon) = Icon::from_name(name) else {
            problems.push(format!("{rel}: no Icon is called {name}"));
            continue;
        };
        let on_disk = std::fs::read(kit_icons().join(rel)).unwrap_or_default();
        let embedded = Assets::find(&format!("icons/{rel}")).unwrap_or_default();
        if embedded != on_disk.as_slice() {
            problems.push(format!("{rel}: the embedded bytes are not the file's"));
        }
        let svg = String::from_utf8_lossy(&on_disk);
        if let Some(problem) = shape(&svg, weight) {
            problems.push(format!("{rel}: {problem}"));
        }
        let hash = icon_support::sha256_hex(&on_disk);
        if entry["sha256"] != hash.as_str() {
            problems.push(format!("{rel}: its SHA-256 is not the manifest's"));
        }
        let key = format!("{w}/{}", icon.phosphor());
        if entry["upstream"] != key.as_str() {
            problems.push(format!("{rel}: its upstream is not {key}"));
        }
        match entry["source"].as_str() {
            Some("phosphor") => {
                if upstream[&key]["sha256"] != hash.as_str() {
                    problems.push(format!("{rel}: not upstream {key}'s bytes"));
                }
            }
            Some("ours") => {
                let drawn = design_icons().join(format!("own/{w}/{}.svg", icon.phosphor()));
                if std::fs::read(&drawn).ok() != Some(on_disk.clone()) {
                    problems.push(format!("{rel}: not draw_icons.py's {}", drawn.display()));
                }
            }
            other => problems.push(format!("{rel}: source {other:?}")),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_folder_the_manifest_and_the_embedded_set_are_the_same_files() {
    let m = manifest();
    let listed: BTreeSet<String> = m["files"]
        .as_object()
        .expect("manifest files")
        .keys()
        .cloned()
        .collect();
    // The icons only: the asset source serves the Kizuna mark too (`mark/`, not an icon).
    let embedded: BTreeSet<String> = Assets::paths()
        .filter_map(|p| p.strip_prefix("icons/").map(str::to_owned))
        .collect();
    assert_eq!(files_on_disk(), listed, "assets/icons against its manifest");
    assert_eq!(embedded, listed, "the embedded files against the manifest");
    // Every icon in every shipped outline weight; the active set in fill.
    for weight in SHIPPED {
        for icon in Icon::ALL {
            let wanted = weight != IconWeight::Fill || icon.has_active();
            assert_eq!(
                icon.file(weight).is_some(),
                wanted,
                "{} in {weight:?}",
                icon.name()
            );
        }
    }
}

#[test]
fn the_readme_lists_every_icon_and_the_licence_is_phosphors() {
    let readme = std::fs::read_to_string(kit_icons().join("README.md")).expect("README.md");
    let rows: Vec<(String, String)> = readme
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            let cells: Vec<String> = line
                .split('|')
                .map(|cell| cell.trim().trim_matches('`').to_owned())
                .collect();
            (cells[1].clone(), cells[2].clone())
        })
        .collect();
    let icons: Vec<(String, String)> = Icon::ALL
        .iter()
        .map(|icon| (icon.name().to_owned(), icon.phosphor().to_owned()))
        .collect();
    assert_eq!(rows, icons, "README.md's list is Icon::ALL, in order");
    let upstream = std::fs::read_to_string(design_icons().join("phosphor/LICENSE"))
        .expect("Phosphor's licence in the design");
    assert_eq!(LICENCE, upstream, "assets/icons/LICENSE is Phosphor's");
    assert!(LICENCE.starts_with("MIT License") && LICENCE.contains("Phosphor Icons"));
}
