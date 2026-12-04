//! Version and source revision of the running binary.
//!
//! Platform layer: generic, no business logic, safe for any app to depend on.

/// Semantic version of the workspace (`[workspace.package] version`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The version shown to people: [`VERSION`], or with a pre-release part for
/// dev builds (`0.1.0-dev.12`, from `KIZUNA_RELEASE` at build time).
pub const RELEASE: &str = env!("KIZUNA_RELEASE");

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

/// Release channel: `"local"` (built from a checkout), `"dev"` (test builds
/// against the dev server) or `"prod"`. `KIZUNA_CHANNEL` at build time.
pub const CHANNEL: &str = env!("KIZUNA_CHANNEL");

/// The server a release build talks to unless `KIZUNA_SERVER_URL` says
/// otherwise: `KIZUNA_DEFAULT_SERVER_URL` at build time, empty for local builds.
pub const DEFAULT_SERVER_URL: &str = env!("KIZUNA_DEFAULT_SERVER_URL");

/// The app's name: "Kizuna", or "Kizuna Dev" for the dev channel, so both
/// install side by side with their own settings.
#[must_use]
pub fn app_name() -> &'static str {
    if CHANNEL == "dev" {
        "Kizuna Dev"
    } else {
        "Kizuna"
    }
}

/// Reverse-DNS id: the macOS bundle id, and on Linux the window's app id and
/// its `.desktop` file's name (Wayland matches them for the dock's icon).
#[must_use]
pub fn app_id() -> &'static str {
    if CHANNEL == "dev" {
        "app.bitbound.kizuna.dev"
    } else {
        "app.bitbound.kizuna"
    }
}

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
    fn release_is_the_version_or_a_pre_release_of_it() {
        assert!(RELEASE == VERSION || RELEASE.starts_with(&format!("{VERSION}-")));
    }

    #[test]
    fn channel_is_known_and_names_the_app() {
        assert!(matches!(CHANNEL, "local" | "dev" | "prod"), "{CHANNEL}");
        assert_eq!(app_name() == "Kizuna Dev", CHANNEL == "dev");
        assert!(CHANNEL == "local" || DEFAULT_SERVER_URL.starts_with("http"));
    }

    #[test]
    fn git_sha_is_hex_or_unknown() {
        assert!(
            GIT_SHA == "unknown" || GIT_SHA.chars().all(|c| c.is_ascii_hexdigit()),
            "unexpected sha {GIT_SHA}"
        );
    }
}
