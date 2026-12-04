//! Versions and the changelog (docs/RELEASING.md).
//!
//! One version for the whole workspace (`[workspace.package] version`,
//! SemVer). `CHANGELOG.md` follows Keep a Changelog: changes collect under
//! `## [Unreleased]`, and a release turns them into `## [X.Y.Z] - date`.
//!
//! - `cargo xtask release X.Y.Z`: bumps the version and dates the
//!   Unreleased notes as X.Y.Z (refuses an empty release or a version that
//!   isn't higher). Commit and tag `vX.Y.Z` yourself; the tag publishes it.
//! - `cargo xtask changelog <Unreleased|X.Y.Z>`: prints that section (the
//!   release workflow's notes); fails if it is missing or empty.
//! - `cargo xtask version`: prints the workspace version.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};

const UNRELEASED: &str = "Unreleased";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the workspace")
        .to_path_buf()
}

pub fn version() -> Result<bool> {
    let cargo = std::fs::read_to_string(root().join("Cargo.toml"))?;
    println!("{}", workspace_version(&cargo)?);
    Ok(true)
}

pub fn changelog(name: Option<&str>) -> Result<bool> {
    let name = name.context("usage: cargo xtask changelog <Unreleased|X.Y.Z>")?;
    let text = std::fs::read_to_string(root().join("CHANGELOG.md"))?;
    let body = section(&text, name).with_context(|| format!("CHANGELOG.md has no [{name}]"))?;
    ensure!(
        has_entries(&body),
        "CHANGELOG.md: [{name}] lists no changes"
    );
    println!("{body}");
    Ok(true)
}

pub fn release(new: Option<&str>) -> Result<bool> {
    let new = new.context("usage: cargo xtask release X.Y.Z")?;
    let cargo_path = root().join("Cargo.toml");
    let log_path = root().join("CHANGELOG.md");
    let cargo = std::fs::read_to_string(&cargo_path)?;
    let log = std::fs::read_to_string(&log_path)?;

    let current = workspace_version(&cargo)?;
    ensure!(
        parse(new)? > parse(&current)?,
        "{new} isn't higher than the current {current}"
    );
    let log = cut(&log, new, &today())?;
    let cargo = set_workspace_version(&cargo, new)?;
    std::fs::write(&log_path, log)?;
    std::fs::write(&cargo_path, cargo)?;
    println!("{current} → {new}: Cargo.toml and CHANGELOG.md updated.");
    println!("Next: cargo check (refreshes Cargo.lock), review, commit, then");
    println!("  git tag v{new} && git push origin main v{new}");
    Ok(true)
}

/// `[workspace.package] version`.
fn workspace_version(cargo: &str) -> Result<String> {
    let doc: toml::Table = cargo.parse()?;
    doc.get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .context("Cargo.toml has no [workspace.package] version")
}

/// The same file with `[workspace.package] version` set (only that line
/// changes, so comments and layout stay).
fn set_workspace_version(cargo: &str, new: &str) -> Result<String> {
    let mut table = "";
    let mut done = false;
    let mut out = String::with_capacity(cargo.len());
    for line in cargo.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            table = trimmed;
        }
        if !done && table == "[workspace.package]" && trimmed.starts_with("version") {
            let end = if line.ends_with('\n') { "\n" } else { "" };
            out.push_str(&format!("version = \"{new}\"{end}"));
            done = true;
        } else {
            out.push_str(line);
        }
    }
    ensure!(done, "Cargo.toml has no [workspace.package] version line");
    Ok(out)
}

/// `X.Y.Z` as numbers (pre-release versions are for dev builds, not here).
fn parse(version: &str) -> Result<(u64, u64, u64)> {
    let parts: Vec<_> = version.split('.').collect();
    let [a, b, c] = parts.as_slice() else {
        bail!("{version:?} isn't X.Y.Z");
    };
    let n = |s: &str| {
        s.parse::<u64>()
            .with_context(|| format!("{version:?} isn't X.Y.Z"))
    };
    Ok((n(a)?, n(b)?, n(c)?))
}

/// The text under `## [name]` up to the next release heading or the link
/// definitions at the end, trimmed.
fn section(text: &str, name: &str) -> Option<String> {
    let heading = format!("## [{name}]");
    let mut lines = text.lines().skip_while(|l| !l.starts_with(&heading));
    lines.next()?;
    let body: Vec<_> = lines
        .take_while(|l| !l.starts_with("## [") && !is_link_definition(l))
        .collect();
    Some(body.join("\n").trim().to_owned())
}

fn is_link_definition(line: &str) -> bool {
    line.starts_with('[') && line.contains("]: ")
}

/// Whether a section says anything beyond empty `### Added` headings.
fn has_entries(body: &str) -> bool {
    body.lines()
        .map(str::trim)
        .any(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("<!--"))
}

/// Dates the Unreleased notes as `version` and opens a fresh Unreleased.
fn cut(text: &str, version: &str, date: &str) -> Result<String> {
    ensure!(
        section(text, version).is_none(),
        "CHANGELOG.md already has [{version}]"
    );
    let notes = section(text, UNRELEASED).context("CHANGELOG.md has no [Unreleased]")?;
    ensure!(
        has_entries(&notes),
        "nothing under [Unreleased] in CHANGELOG.md: write what changed first"
    );
    let heading = format!("## [{UNRELEASED}]");
    let mut out = String::with_capacity(text.len() + 64);
    let mut lines = text.lines().peekable();
    // Everything before Unreleased, then the new empty Unreleased.
    for line in lines.by_ref() {
        if line.starts_with(&heading) {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&format!(
        "{heading}\n\n## [{version}] - {date}\n\n{notes}\n\n"
    ));
    // Skip the old Unreleased body, keep the rest.
    while lines
        .peek()
        .is_some_and(|l| !l.starts_with("## [") && !is_link_definition(l))
    {
        lines.next();
    }
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

/// Today in UTC, `YYYY-MM-DD` (civil-from-days, Howard Hinnant).
fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Added\n\n- Threads.\n\n## [0.1.0] - 2026-12-01\n\n### Added\n\n- First.\n\n[Unreleased]: https://example.org/compare\n";

    #[test]
    fn reads_a_section_up_to_the_next_one() {
        assert_eq!(
            section(LOG, "Unreleased").unwrap(),
            "### Added\n\n- Threads."
        );
        assert_eq!(section(LOG, "0.1.0").unwrap(), "### Added\n\n- First.");
        assert!(section(LOG, "0.2.0").is_none());
    }

    #[test]
    fn cutting_dates_the_notes_and_opens_a_new_unreleased() {
        let out = cut(LOG, "0.2.0", "2026-12-04").unwrap();
        assert_eq!(section(&out, "Unreleased").unwrap(), "");
        assert_eq!(section(&out, "0.2.0").unwrap(), "### Added\n\n- Threads.");
        assert_eq!(section(&out, "0.1.0").unwrap(), "### Added\n\n- First.");
        assert!(out.contains("## [0.2.0] - 2026-12-04"));
        assert!(out.starts_with("# Changelog\n\nIntro.\n\n## [Unreleased]\n"));
        assert!(out.ends_with("[Unreleased]: https://example.org/compare\n"));
    }

    #[test]
    fn an_empty_release_or_a_repeat_is_refused() {
        let empty = "## [Unreleased]\n\n### Added\n\n### Fixed\n";
        assert!(cut(empty, "0.2.0", "2026-12-04").is_err());
        assert!(cut(LOG, "0.1.0", "2026-12-04").is_err());
    }

    #[test]
    fn only_the_workspace_version_changes() {
        let cargo = "[workspace]\nmembers = []\n\n[workspace.package]\nedition = \"2024\"\nversion = \"0.1.0\" # comment\n\n[workspace.dependencies]\nversion = \"1\"\n";
        let out = set_workspace_version(cargo, "0.2.0").unwrap();
        assert_eq!(workspace_version(&out).unwrap(), "0.2.0");
        assert!(out.contains("[workspace.dependencies]\nversion = \"1\"\n"));
        assert_eq!(out.lines().count(), cargo.lines().count());
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(parse("0.10.0").unwrap() > parse("0.9.9").unwrap());
        assert!(parse("1.0").is_err());
        assert!(parse("1.0.0-dev.3").is_err());
    }

    #[test]
    fn dates_are_civil() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_426), (2025, 12, 4));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }
}
