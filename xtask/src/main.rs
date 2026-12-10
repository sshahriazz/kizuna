//! `cargo xtask <command>`: repository tooling.
//!
//! check-boundaries         enforce the layer rules of docs/02-ARCHITECTURE.md §3.2, the kit and
//!                          token rules, and the portable crates' rules (ADR 038): dependencies,
//!                          shipped code, and [lints] (the workspace's, plus the strict four); and
//!                          the v2 UI bans (docs/CLIENT-WORK.md V1.8): no raw sizes, colours or
//!                          durations outside the kit's token layer, no animation outside the kit,
//!                          files ≤ 500 lines, no naming the active identity, no cached theme values,
//!                          the press core's a11y slot, no kit state types outside the kit
//! check-catalog            contracts/catalog.toml is consistent (docs/design/client-contract.md),
//!                          and what done slices ship is spelled by contract consts
//! ledger                   the catalog's coverage in the v2 client: client paths, unread derived
//!                          values and local state, inventory items without a v2 phase (lists gaps;
//!                          fails only on broken data; `just ledger`)
//! check-portable-targets   every portable crate lints clean (clippy) for wasm32 (ADR 038; `just portable`)
//! licence-gate-selftest    prove cargo-deny rejects GPL/AGPL/BUSL/SSPL/LGPL crates
//! licences [--check]       generate (or verify) apps/*/licenses.json via cargo-about
//! check-infra-licences     every infrastructure image is in the licence register
//! version                  print the workspace version
//! changelog <section>      print a CHANGELOG.md section (Unreleased or X.Y.Z)
//! release X.Y.Z            bump the version and date the Unreleased notes
//! sqlx-prepare [--check]   refresh (or verify) .sqlx/, the compile-time query metadata

mod boundaries;
mod catalog;
mod infra_licences;
mod ledger;
mod licence_gate;
mod licences;
mod portable_targets;
mod release;
mod sqlx_prepare;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-boundaries") => boundaries::run(),
        Some("check-catalog") => catalog::run(),
        Some("ledger") => ledger::run(),
        Some("check-portable-targets") => portable_targets::run(),
        Some("licence-gate-selftest") => licence_gate::run(),
        Some("licences") => licences::run(args.get(1).is_some_and(|a| a == "--check")),
        Some("check-infra-licences") => infra_licences::run(),
        Some("version") => release::version(),
        Some("changelog") => release::changelog(args.get(1).map(String::as_str)),
        Some("release") => release::release(args.get(1).map(String::as_str)),
        Some("sqlx-prepare") => sqlx_prepare::run(args.get(1).is_some_and(|a| a == "--check")),
        _ => {
            eprintln!(
                "usage: cargo xtask <check-boundaries | check-catalog | ledger | check-portable-targets | licence-gate-selftest | licences [--check] | check-infra-licences | version | changelog <section> | release X.Y.Z | sqlx-prepare [--check]>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("xtask error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
