//! Version and source revision of the running binary.
//!
//! Platform layer: generic, no business logic, safe for any app to depend on.

/// Semantic version of the workspace (`[workspace.package] version`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short git commit the binary was built from, or `"unknown"`.
pub const GIT_SHA: &str = env!("KIZUNA_GIT_SHA");

/// [`GIT_SHA`] plus `-dirty` when tracked files had uncommitted changes.
pub const GIT_DESCRIBE: &str = env!("KIZUNA_GIT_DESCRIBE");

/// `"<version> (<commit>)"`, e.g. `"0.1.0 (7a02071c1e2f)"`. Usable in `clap` attributes.
pub const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("KIZUNA_GIT_DESCRIBE"),
    ")"
);

/// Whether the build had uncommitted changes to tracked files.
#[must_use]
pub fn is_dirty() -> bool {
    GIT_DESCRIBE.ends_with("-dirty")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_workspace_semver() {
        let parts: Vec<_> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "expected MAJOR.MINOR.PATCH, got {VERSION}");
        assert!(parts.iter().all(|p| p.parse::<u64>().is_ok()));
    }

    #[test]
    fn long_version_combines_version_and_commit() {
        assert_eq!(LONG_VERSION, format!("{VERSION} ({GIT_DESCRIBE})"));
        assert!(GIT_DESCRIBE.starts_with(GIT_SHA));
    }

    #[test]
    fn git_sha_is_hex_or_unknown() {
        assert!(
            GIT_SHA == "unknown" || GIT_SHA.chars().all(|c| c.is_ascii_hexdigit()),
            "unexpected sha {GIT_SHA}"
        );
    }
}
