//! `cargo xtask check-infra-licences`: every container image in `deploy/` must be
//! listed in `deploy/licence-register.toml` with an allowed licence: images the
//! compose files run, and the base images (`FROM`) our own images are built on
//! (we redistribute those). Our own images ([`OWN_IMAGES`]) are not services
//! next to Kizuna but Kizuna itself: their crates pass `cargo deny` and their
//! notices ship inside.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// OSI-approved licences allowed for separate, unmodified infrastructure services.
pub const ALLOWED: &[&str] = &[
    "Apache-2.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "PostgreSQL",
    "MPL-2.0",
    "AGPL-3.0",
    "GPL-2.0",
    "GPL-3.0",
];

/// Images built from this repository.
pub const OWN_IMAGES: &[&str] = &["ghcr.io/sshahriazz/kizuna-server"];

/// Source-available or proprietary: never allowed, even as a separate service.
pub const FORBIDDEN: &[&str] = &[
    "BUSL-1.1",
    "SSPL-1.0",
    "Elastic-2.0",
    "RSAL",
    "Commons-Clause",
    "proprietary",
];

#[derive(Deserialize)]
struct Register {
    service: Vec<Service>,
}

#[derive(Deserialize)]
#[allow(dead_code)] // fields documented in the register; only some are checked
struct Service {
    name: String,
    role: String,
    images: Vec<String>,
    licence: String,
    source: String,
    notes: Option<String>,
}

pub fn run() -> Result<bool> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("workspace root")?
        .to_path_buf();
    let register: Register = toml::from_str(
        &std::fs::read_to_string(root.join("deploy/licence-register.toml"))
            .context("reading deploy/licence-register.toml")?,
    )
    .context("parsing deploy/licence-register.toml")?;
    let images = deployed_images(&root.join("deploy"))?;
    let problems = check(&register.service, &images);
    for p in &problems {
        println!("✗ {p}");
    }
    if problems.is_empty() {
        println!(
            "infra licences ok: {} images, {} registered services",
            images.len(),
            register.service.len()
        );
    }
    Ok(problems.is_empty())
}

fn check(services: &[Service], images: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    for s in services {
        if FORBIDDEN.iter().any(|f| s.licence.contains(f)) {
            problems.push(format!("{}: licence {} is forbidden", s.name, s.licence));
        } else if !ALLOWED.contains(&s.licence.as_str()) {
            problems.push(format!(
                "{}: licence {} is not on the allowlist",
                s.name, s.licence
            ));
        }
    }
    for (file, image) in images {
        let repo = image_repository(image);
        if OWN_IMAGES.contains(&repo) {
            continue;
        }
        if !services.iter().any(|s| s.images.iter().any(|i| i == repo)) {
            problems.push(format!(
                "{file}: image {image} is not in deploy/licence-register.toml"
            ));
        }
    }
    problems
}

/// `registry/org/name:tag@digest` → `registry/org/name`.
fn image_repository(image: &str) -> &str {
    let no_digest = image.split('@').next().unwrap_or(image);
    // A ':' after the last '/' is a tag; one before it is a registry port.
    match (no_digest.rfind(':'), no_digest.rfind('/')) {
        (Some(colon), Some(slash)) if colon > slash => &no_digest[..colon],
        (Some(colon), None) => &no_digest[..colon],
        _ => no_digest,
    }
}

/// `(file, image)` for every `image:` line in YAML files under `dir`, and every
/// `FROM` line in Dockerfiles.
fn deployed_images(dir: &Path) -> Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).with_context(|| format!("reading {}", d.display()))? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n == "Dockerfile") {
                let text = std::fs::read_to_string(&path)?;
                for image in from_images(&text) {
                    found.push((path.display().to_string(), image.to_owned()));
                }
            } else if path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
                let text = std::fs::read_to_string(&path)?;
                for line in text.lines() {
                    if let Some(image) = line.trim().strip_prefix("image:") {
                        let image = image.trim().trim_matches(['"', '\'']);
                        if image.contains("${") {
                            bail!(
                                "{}: templated image {image} cannot be checked",
                                path.display()
                            );
                        }
                        found.push((path.display().to_string(), image.to_owned()));
                    }
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The images of a Dockerfile's `FROM` lines (not earlier stages by name).
fn from_images(dockerfile: &str) -> Vec<&str> {
    let mut stages = Vec::new();
    let mut images = Vec::new();
    for line in dockerfile.lines() {
        let mut words = line.split_whitespace();
        if !words.next().is_some_and(|w| w.eq_ignore_ascii_case("FROM")) {
            continue;
        }
        let Some(image) = words.find(|w| !w.starts_with("--")) else {
            continue;
        };
        if !stages.contains(&image) {
            images.push(image);
        }
        if words.next().is_some_and(|w| w.eq_ignore_ascii_case("AS"))
            && let Some(stage) = words.next()
        {
            stages.push(stage);
        }
    }
    images
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svc(name: &str, licence: &str, images: &[&str]) -> Service {
        Service {
            name: name.into(),
            role: String::new(),
            images: images.iter().map(|s| (*s).to_owned()).collect(),
            licence: licence.into(),
            source: String::new(),
            notes: None,
        }
    }

    #[test]
    fn image_repository_strips_tags_and_digests_but_not_ports() {
        assert_eq!(image_repository("nats:2.15.3-alpine"), "nats");
        assert_eq!(
            image_repository("public.ecr.aws/zinclabs/openobserve:v1.2.0"),
            "public.ecr.aws/zinclabs/openobserve"
        );
        assert_eq!(image_repository("reg:5000/team/app"), "reg:5000/team/app");
        assert_eq!(
            image_repository("valkey/valkey@sha256:abc"),
            "valkey/valkey"
        );
    }

    #[test]
    fn unregistered_images_and_source_available_licences_fail() {
        let services = [
            svc("Vault", "BUSL-1.1", &["hashicorp/vault"]),
            svc("Valkey", "BSD-3-Clause", &["valkey/valkey"]),
        ];
        let images = [
            ("x.yml".to_owned(), "valkey/valkey:9".to_owned()),
            ("x.yml".to_owned(), "redis:7.4".to_owned()),
        ];
        let problems = check(&services, &images);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("BUSL-1.1 is forbidden"));
        assert!(problems[1].contains("redis:7.4"));
    }

    #[test]
    fn base_images_are_checked_but_earlier_stages_and_our_own_images_are_not() {
        let dockerfile = "FROM --platform=linux/arm64 rust:1 AS build\nRUN x\nFROM build AS again\nfrom gcr.io/distroless/cc-debian13:nonroot@sha256:ab\n";
        assert_eq!(
            from_images(dockerfile),
            ["rust:1", "gcr.io/distroless/cc-debian13:nonroot@sha256:ab"]
        );
        let images = [(
            "x.yml".to_owned(),
            "ghcr.io/sshahriazz/kizuna-server:dev".to_owned(),
        )];
        assert!(check(&[], &images).is_empty());
    }

    #[test]
    fn the_real_register_and_deploy_files_pass() {
        assert!(run().unwrap());
    }
}
