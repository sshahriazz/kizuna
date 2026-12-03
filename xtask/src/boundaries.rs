//! Layer and naming rules for workspace crates (docs/02-ARCHITECTURE.md §3.2).
//!
//! The decisive rule: a module never depends on another module, and a client
//! feature never depends on another feature. They interact only via contracts,
//! wired together in an app.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Platform,
    Contract,
    Module,
    Client,
    Feature,
    App,
    Tooling,
}

impl Layer {
    fn from_dir(top: &str) -> Option<Self> {
        Some(match top {
            "platform" => Self::Platform,
            "contracts" => Self::Contract,
            "modules" => Self::Module,
            "client" => Self::Client,
            "features" => Self::Feature,
            "apps" => Self::App,
            "xtask" | "tools" => Self::Tooling,
            _ => return None,
        })
    }

    /// Required crate-name prefix, if the layer has one.
    fn name_prefix(self) -> Option<&'static str> {
        match self {
            Self::Platform | Self::Client | Self::App => Some("kizuna-"),
            Self::Contract => Some("kizuna-contract-"),
            Self::Module => Some("kizuna-module-"),
            Self::Feature => Some("kizuna-feature-"),
            Self::Tooling => None,
        }
    }
}

/// A crate in the workspace.
#[derive(Debug, Clone)]
pub struct Crate {
    pub name: String,
    pub layer: Layer,
}

/// Why `from → to` is forbidden, or `None` if allowed.
#[must_use]
pub fn violation(from: &Crate, to: &Crate) -> Option<String> {
    use Layer::{App, Client, Contract, Feature, Module, Platform, Tooling};
    let allowed = match (from.layer, to.layer) {
        (Tooling, _) | (App, Platform | Contract | Module | Client | Feature) => true,
        (Platform, Platform) => true,
        // Contracts are self-describing; only the shared wire envelope may be referenced.
        (Contract, Contract) => to.name == "kizuna-contract-envelope",
        (Module, Platform | Contract) => true,
        (Client, Platform | Contract | Client) => true,
        (Feature, Platform | Contract | Client) => true,
        _ => false,
    };
    if allowed {
        return None;
    }
    let why = match (from.layer, to.layer) {
        (Module, Module) => {
            "modules must not depend on other modules; use the other module's contract and a port wired in the app"
        }
        (Feature, Feature) => {
            "features must not depend on other features; share via client foundation or contracts"
        }
        (_, App) => "nothing may depend on an app (apps are composition roots)",
        (_, Tooling) => "nothing may depend on tooling",
        (Platform, _) => {
            "platform crates are generic plumbing and must not know contracts, modules, client or apps"
        }
        (Contract, _) => "contracts may only reference kizuna-contract-envelope",
        _ => "layer rule violated",
    };
    Some(format!(
        "{} ({:?}) → {} ({:?}): {why}",
        from.name, from.layer, to.name, to.layer
    ))
}

/// Naming rule for a crate in a layer.
/// The one crate allowed to define colours.
const UI_KIT: &str = "kizuna-ui-kit";

/// 1-based line numbers that construct a colour from a literal.
#[must_use]
pub fn colour_literals(source: &str) -> Vec<usize> {
    const PATTERNS: [&str; 4] = ["rgb(0x", "rgba(0x", "hsla(", "Rgba {"];
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or_default();
            PATTERNS.iter().any(|p| code.contains(p))
        })
        .map(|(i, _)| i + 1)
        .collect()
}

fn rust_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

#[must_use]
pub fn naming_violation(c: &Crate) -> Option<String> {
    let prefix = c.layer.name_prefix()?;
    (!c.name.starts_with(prefix)).then(|| {
        format!(
            "{} ({:?}): crate name must start with `{prefix}`",
            c.name, c.layer
        )
    })
}

pub fn run() -> Result<bool> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .context("running cargo metadata")?;
    if !out.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let meta: Value = serde_json::from_slice(&out.stdout)?;
    let root = PathBuf::from(meta["workspace_root"].as_str().context("workspace_root")?);

    // crate directory → Crate
    let mut by_dir: BTreeMap<PathBuf, Crate> = BTreeMap::new();
    let mut problems = Vec::new();
    let packages = meta["packages"].as_array().context("packages")?;
    for p in packages {
        let name = p["name"].as_str().context("name")?.to_owned();
        let dir = Path::new(p["manifest_path"].as_str().context("manifest_path")?)
            .parent()
            .context("manifest dir")?
            .to_path_buf();
        let top = dir
            .strip_prefix(&root)
            .ok()
            .and_then(|rel| rel.components().next())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default();
        match Layer::from_dir(&top) {
            Some(layer) => {
                by_dir.insert(dir, Crate { name, layer });
            }
            None => problems.push(format!(
                "{name}: lives in `{top}/`, which is not a known layer directory"
            )),
        }
    }

    for c in by_dir.values() {
        problems.extend(naming_violation(c));
    }

    let mut edges = 0;
    for p in packages {
        let from_dir = Path::new(p["manifest_path"].as_str().unwrap_or_default())
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let Some(from) = by_dir.get(&from_dir) else {
            continue;
        };
        for dep in p["dependencies"].as_array().into_iter().flatten() {
            let Some(path) = dep["path"].as_str() else {
                continue;
            }; // external crate
            let Some(to) = by_dir.get(Path::new(path)) else {
                continue;
            };
            edges += 1;
            problems.extend(violation(from, to));
        }
    }

    // Design tokens (docs/04-DESIGN-LANGUAGE.md §13): only the UI kit may spell colours.
    let mut scanned = 0;
    for (dir, c) in &by_dir {
        if !matches!(c.layer, Layer::Client | Layer::Feature | Layer::App) || c.name == UI_KIT {
            continue;
        }
        for file in rust_files(&dir.join("src"))? {
            scanned += 1;
            let text = std::fs::read_to_string(&file)?;
            for line in colour_literals(&text) {
                problems.push(format!(
                    "{}:{line}: raw colour; use a kizuna-ui-kit theme token (cx.theme().colors)",
                    file.strip_prefix(&root).unwrap_or(&file).display()
                ));
            }
        }
    }

    if problems.is_empty() {
        println!("token check ok: no raw colours in {scanned} client/app source files");
        println!(
            "boundaries ok: {} workspace crates, {edges} internal dependency edges checked",
            by_dir.len()
        );
        Ok(true)
    } else {
        eprintln!("boundary violations ({}):", problems.len());
        for p in &problems {
            eprintln!("  ✗ {p}");
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, layer: Layer) -> Crate {
        Crate {
            name: name.into(),
            layer,
        }
    }

    #[test]
    fn module_to_module_is_forbidden() {
        let v = violation(
            &c("kizuna-module-messaging", Layer::Module),
            &c("kizuna-module-access", Layer::Module),
        );
        assert!(v.unwrap().contains("must not depend on other modules"));
    }

    #[test]
    fn raw_colours_are_found_but_comments_are_not() {
        let src = "let a = c.bg_app;\nlet b = rgb(0x0f_11_15);\n// rgb(0x123456) in a comment\nlet d = gpui::hsla(0.5, 0.1, 0.2, 1.0);";
        assert_eq!(colour_literals(src), vec![2, 4]);
    }

    #[test]
    fn module_may_use_platform_and_contracts() {
        let m = c("kizuna-module-messaging", Layer::Module);
        assert!(violation(&m, &c("kizuna-kernel", Layer::Platform)).is_none());
        assert!(violation(&m, &c("kizuna-contract-access", Layer::Contract)).is_none());
    }

    #[test]
    fn feature_to_feature_is_forbidden() {
        assert!(
            violation(
                &c("kizuna-feature-settings", Layer::Feature),
                &c("kizuna-feature-onboarding", Layer::Feature)
            )
            .is_some()
        );
    }

    #[test]
    fn platform_must_not_know_business_layers() {
        let p = c("kizuna-kernel", Layer::Platform);
        for to in [
            c("kizuna-contract-identity", Layer::Contract),
            c("kizuna-module-identity", Layer::Module),
            c("kizuna-server", Layer::App),
        ] {
            assert!(
                violation(&p, &to).is_some(),
                "platform → {to:?} must be rejected"
            );
        }
    }

    #[test]
    fn contracts_only_reference_the_envelope() {
        let k = c("kizuna-contract-messaging", Layer::Contract);
        assert!(violation(&k, &c("kizuna-contract-envelope", Layer::Contract)).is_none());
        assert!(violation(&k, &c("kizuna-contract-identity", Layer::Contract)).is_some());
    }

    #[test]
    fn apps_compose_everything_but_nothing_depends_on_apps() {
        let app = c("kizuna-server", Layer::App);
        assert!(violation(&app, &c("kizuna-module-identity", Layer::Module)).is_none());
        assert!(violation(&c("kizuna-module-identity", Layer::Module), &app).is_some());
    }

    #[test]
    fn naming_prefixes_are_enforced() {
        assert!(naming_violation(&c("identity", Layer::Module)).is_some());
        assert!(naming_violation(&c("kizuna-module-identity", Layer::Module)).is_none());
        assert!(naming_violation(&c("xtask", Layer::Tooling)).is_none());
    }
}
