//! Captures the git commit at build time.
//!
//! `KIZUNA_GIT_SHA` can be set explicitly (CI, container builds without `.git`);
//! otherwise it is read from git. Falls back to "unknown" so builds never fail
//! because git is missing.
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=KIZUNA_GIT_SHA");

    let sha = std::env::var("KIZUNA_GIT_SHA")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| git(&["rev-parse", "--short=12", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_owned());

    // Tracked files modified → "-dirty", so a screenshot never lies about what was built.
    let dirty =
        git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());

    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/index");
        println!("cargo:rerun-if-changed={dir}/packed-refs");
        if let Some(head_ref) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={dir}/{head_ref}");
        }
    }

    let describe = if dirty {
        format!("{sha}-dirty")
    } else {
        sha.clone()
    };
    println!("cargo:rustc-env=KIZUNA_GIT_SHA={sha}");
    println!("cargo:rustc-env=KIZUNA_GIT_DESCRIBE={describe}");

    // Release channel and the server it talks to (the release workflow sets
    // both). A dev or prod build without a server would quietly point at
    // localhost on testers' machines, so that fails the build.
    println!("cargo:rerun-if-env-changed=KIZUNA_CHANNEL");
    println!("cargo:rerun-if-env-changed=KIZUNA_DEFAULT_SERVER_URL");
    let channel = std::env::var("KIZUNA_CHANNEL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local".to_owned());
    assert!(
        matches!(channel.as_str(), "local" | "dev" | "prod"),
        "KIZUNA_CHANNEL must be local, dev or prod, not {channel:?}"
    );
    let server = std::env::var("KIZUNA_DEFAULT_SERVER_URL").unwrap_or_default();
    assert!(
        channel == "local" || server.starts_with("https://") || server.starts_with("http://"),
        "a {channel} build needs KIZUNA_DEFAULT_SERVER_URL (http:// or https://)"
    );
    // The version shown to people: Cargo's, or a dev build's 0.1.0-dev.12.
    println!("cargo:rerun-if-env-changed=KIZUNA_RELEASE");
    let cargo_version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets it");
    let release = std::env::var("KIZUNA_RELEASE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| cargo_version.clone());
    assert!(
        release == cargo_version || release.starts_with(&format!("{cargo_version}-")),
        "KIZUNA_RELEASE {release:?} must be {cargo_version} or {cargo_version}-<pre-release>"
    );
    println!("cargo:rustc-env=KIZUNA_RELEASE={release}");
    println!("cargo:rustc-env=KIZUNA_CHANNEL={channel}");
    println!("cargo:rustc-env=KIZUNA_DEFAULT_SERVER_URL={server}");
}
