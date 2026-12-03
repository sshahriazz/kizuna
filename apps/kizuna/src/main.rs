//! `kizuna`: the Kizuna server binary (composition root).
//!
//! Slice 0.1 only identifies itself. `serve`, `doctor`, `migrate`, … arrive in
//! the following slices (docs/01-SOFTWARE-DESIGN.md §9.3).

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "kizuna",
    version = kizuna_build_info::LONG_VERSION,
    about = "Kizuna chat server: one clusterable binary"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print version and source commit.
    Version,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Version) | None => println!("{}", banner()),
    }
    Ok(())
}

fn banner() -> String {
    format!("kizuna {}", kizuna_build_info::LONG_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn banner_names_binary_version_and_commit() {
        let b = banner();
        assert!(b.starts_with("kizuna "));
        assert!(b.contains(kizuna_build_info::VERSION));
        assert!(b.contains(kizuna_build_info::GIT_SHA));
    }
}
