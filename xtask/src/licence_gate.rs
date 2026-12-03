//! `cargo xtask licence-gate-selftest`: proves the licence gate actually blocks.
//!
//! Generates tiny throwaway projects (in `target/licence-gate/`), each depending on
//! one path crate with a given licence, and runs `cargo deny check licenses` on
//! them with the repository's real `deny.toml`. GPL, LGPL and source-available
//! licences must be rejected; permissive licences, MPL and AGPL (approved
//! 2026-12-03) must pass. No network needed.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// (fixture name, SPDX licence of the dependency, must the gate accept it?)
pub const CASES: &[(&str, &str, bool)] = &[
    ("gpl", "GPL-3.0-only", false),
    // Business Source License: source-available, not open source.
    ("busl", "BUSL-1.1", false),
    ("sspl", "SSPL-1.0", false),
    ("lgpl", "LGPL-2.1-or-later", false),
    // Controls: the gate must not be "reject everything".
    ("mit", "MIT", true),
    // Approved copyleft: file-level (MPL) and network (AGPL).
    ("mpl", "MPL-2.0", true),
    ("agpl", "AGPL-3.0-only", true),
    // Boost Software License, permissive; easily confused with BUSL.
    ("boost", "BSL-1.0", true),
];

pub fn run() -> Result<bool> {
    let root = workspace_root()?;
    let deny_toml = root.join("deny.toml");
    let base = root.join("target/licence-gate");
    let mut all_ok = true;
    for &(name, licence, accept) in CASES {
        let dir = base.join(name);
        write_fixture(&dir, name, licence)?;
        let output = Command::new("cargo")
            .args(["deny", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .arg("--config")
            .arg(&deny_toml)
            .args(["check", "licenses"])
            .output()
            .context("running cargo-deny (install it: cargo install cargo-deny --locked)")?;
        let accepted = output.status.success();
        let verdict = if accepted == accept { "ok" } else { "WRONG" };
        println!(
            "{verdict:5} {licence:<18} expected {:<8} got {}",
            if accept { "accepted" } else { "rejected" },
            if accepted { "accepted" } else { "rejected" }
        );
        if accepted != accept {
            all_ok = false;
            eprintln!("{}", String::from_utf8_lossy(&output.stderr));
        }
    }
    if all_ok {
        println!(
            "licence gate ok: {} fixtures behaved as expected",
            CASES.len()
        );
    }
    Ok(all_ok)
}

fn write_fixture(dir: &Path, name: &str, licence: &str) -> Result<()> {
    let dep = dir.join("dep");
    std::fs::create_dir_all(dep.join("src"))?;
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"licence-gate-{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
             [dependencies]\nfixture-dep-{name} = {{ path = \"dep\" }}\n\n[workspace]\n"
        ),
    )?;
    std::fs::write(dir.join("src/lib.rs"), "")?;
    // Not `publish = false`: the gate checks every crate that could be published.
    std::fs::write(
        dep.join("Cargo.toml"),
        format!(
            "[package]\nname = \"fixture-dep-{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             license = \"{licence}\"\ndescription = \"licence gate fixture\"\n"
        ),
    )?;
    std::fs::write(dep.join("src/lib.rs"), "")?;
    Ok(())
}

fn workspace_root() -> Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match manifest_dir.parent() {
        Some(root) if root.join("deny.toml").is_file() => Ok(root.to_path_buf()),
        _ => bail!(
            "cannot find the workspace root from {}",
            manifest_dir.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cases_cover_every_forbidden_family_and_every_approved_one() {
        let rejected: Vec<_> = CASES.iter().filter(|c| !c.2).map(|c| c.1).collect();
        for family in ["GPL", "BUSL", "SSPL", "LGPL"] {
            assert!(
                rejected.iter().any(|l| l.starts_with(family)),
                "{family} must be tested as rejected"
            );
        }
        let accepted: Vec<_> = CASES.iter().filter(|c| c.2).map(|c| c.1).collect();
        // Approved copyleft (2026-12-03) must keep passing, next to a permissive control.
        for family in ["MIT", "MPL", "AGPL"] {
            assert!(
                accepted.iter().any(|l| l.starts_with(family)),
                "{family} must be tested as accepted"
            );
        }
    }

    #[test]
    fn fixture_has_a_publishable_dependency_with_the_licence() {
        let dir =
            std::env::temp_dir().join(format!("kizuna-licence-fixture-{}", std::process::id()));
        write_fixture(&dir, "t", "GPL-3.0-only").unwrap();
        let dep = std::fs::read_to_string(dir.join("dep/Cargo.toml")).unwrap();
        assert!(dep.contains("license = \"GPL-3.0-only\"") && !dep.contains("publish"));
        let app = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(
            app.contains("[workspace]"),
            "standalone, not part of our workspace"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
