//! `cargo xtask check-portable-targets` (`just portable`): every portable
//! crate (`[package.metadata.kizuna] portable = true`, ADR 038) type-checks
//! and lints clean (clippy, `-D warnings`) for every host it must run on
//! that this machine does not: wasm32 today, the mobile targets when
//! Flutter's F.1 starts (docs/CLIENT-WORK.md C0.5). Clippy rather than
//! check, so code behind a wasm-only `cfg` meets the strict lints too.
//!
//! The list comes from the marker, never by hand, so a new portable crate
//! is checked from the commit that marks it. Each crate is checked on its
//! own (`-p` one at a time): cargo then resolves features for that crate
//! alone, so a check of core sees only what core itself asks for (Tokio's
//! `sync`, fastrand without `std`), not what store or another crate adds.
//! Shipped targets only (lib, bins): tests and dev-dependencies stay native.
//!
//! `check-boundaries` is the rule (no GPUI, sockets, threads, clock reads,
//! keychain); this is the proof that the result really builds there.

use std::process::Command;

use anyhow::{Context, Result};

/// The targets every portable crate must build for. `wasm32-unknown-unknown`
/// is the browser (Flutter web); `rust-toolchain.toml` installs it.
const TARGETS: [&str; 1] = ["wasm32-unknown-unknown"];

pub fn run() -> Result<bool> {
    let crates = crate::boundaries::portable_crates()?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut failed = Vec::new();
    for target in TARGETS {
        for name in &crates {
            println!("portable: linting {name} for {target}");
            let status = Command::new(&cargo)
                .args(["clippy", "--quiet", "--target", target, "--package", name])
                .args(["--", "-D", "warnings"])
                .status()
                .with_context(|| format!("running cargo clippy for {name} ({target})"))?;
            if !status.success() {
                failed.push(format!("{name} ({target})"));
            }
        }
    }
    if failed.is_empty() {
        println!(
            "portable targets ok: {} portable crates ({}) build and lint clean for {}",
            crates.len(),
            crates.join(", "),
            TARGETS.join(", ")
        );
        Ok(true)
    } else {
        eprintln!("portable crates that do not build ({}):", failed.len());
        for f in &failed {
            eprintln!("  ✗ {f}");
        }
        Ok(false)
    }
}
