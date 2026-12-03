//! `cargo xtask <command>`: repository tooling.
//!
//! check-boundaries         enforce the layer rules of docs/02-ARCHITECTURE.md §3.2
//! licence-gate-selftest    prove cargo-deny rejects GPL/AGPL/BUSL/SSPL/LGPL crates
//! licences [--check]       generate (or verify) apps/*/licenses.json via cargo-about
//! check-infra-licences     every infrastructure image is in the licence register

mod boundaries;
mod infra_licences;
mod licence_gate;
mod licences;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-boundaries") => boundaries::run(),
        Some("licence-gate-selftest") => licence_gate::run(),
        Some("licences") => licences::run(args.get(1).is_some_and(|a| a == "--check")),
        Some("check-infra-licences") => infra_licences::run(),
        _ => {
            eprintln!(
                "usage: cargo xtask <check-boundaries | licence-gate-selftest | licences [--check] | check-infra-licences>"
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
