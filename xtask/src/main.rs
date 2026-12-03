//! `cargo xtask <command>`: repository tooling.
//!
//! check-boundaries   enforce the layer rules of docs/02-ARCHITECTURE.md §3.2

mod boundaries;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-boundaries") => boundaries::run(),
        _ => {
            eprintln!("usage: cargo xtask check-boundaries");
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
