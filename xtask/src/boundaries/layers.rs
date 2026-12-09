//! Layer and naming rules (docs/02-ARCHITECTURE.md §3.2): which layer may
//! depend on which, and the crate-name prefix each layer requires.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::workspace::Workspace;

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
    pub fn from_dir(top: &str) -> Option<Self> {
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

/// Every member lives in a layer directory, is named for it, and depends
/// (dev and build dependencies included) only on what its layer allows.
/// Returns the problems, the crates in a layer and the internal edges checked.
pub fn check(ws: &Workspace) -> (Vec<String>, usize, usize) {
    let mut problems = Vec::new();
    // crate directory → (package id, Crate)
    let mut by_dir: BTreeMap<PathBuf, (&str, Crate)> = BTreeMap::new();
    for (id, m) in &ws.members {
        match m.layer {
            Some(layer) => {
                let krate = Crate {
                    name: m.name.clone(),
                    layer,
                };
                problems.extend(naming_violation(&krate));
                by_dir.insert(m.dir.clone(), (id, krate));
            }
            None => problems.push(format!(
                "{}: lives in `{}/`, which is not a known layer directory",
                m.name, m.top
            )),
        }
    }

    let mut edges = 0;
    for (id, from) in by_dir.values() {
        let Some(package) = ws.packages.get(*id) else {
            continue;
        };
        for dep in &package.declared {
            // External crates have no path.
            let Some((_, to)) = dep.path.as_ref().and_then(|p| by_dir.get(p)) else {
                continue;
            };
            if to.name == from.name {
                // A crate's dev-dependency on itself (to turn on a feature in
                // its own tests) crosses no boundary.
                continue;
            }
            edges += 1;
            problems.extend(violation(from, to));
        }
    }
    (problems, by_dir.len(), edges)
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
