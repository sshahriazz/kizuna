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
}
