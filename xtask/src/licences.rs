//! `cargo xtask licences [--check]`: generate the third-party notices embedded in
//! each binary (`apps/*/licenses.json`) from `cargo-about`.
//!
//! `--check` regenerates in memory and fails if a committed file is stale (CI),
//! so a dependency change cannot ship without its notice.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use kizuna_notices::{CrateNotice, LicenceText, Notices, SCHEMA_VERSION};
use serde_json::Value;

/// `(name, version)` of a crate.
type CrateKey = (String, String);

/// (binary name, manifest, output) for every binary we ship.
const BINARIES: &[(&str, &str, &str)] = &[
    (
        "kizuna",
        "apps/kizuna/Cargo.toml",
        "apps/kizuna/licenses.json",
    ),
    (
        "kizuna-desktop",
        "apps/kizuna-desktop/Cargo.toml",
        "apps/kizuna-desktop/licenses.json",
    ),
];

/// Non-crate software embedded in a binary: (binary, name, version, SPDX,
/// licence name, source, licence file). The desktop's are its kit's fonts
/// (the three identities', `client/ui-kit/assets/fonts/README.md`), icons
/// (K10, docs/04 §8.5) and emoji (K20, docs/04 §8.8.1: each emoji file is a
/// notice `docs/design/kit_emoji.py` writes, the text About shows and then the
/// licence). Every licence is OSI-approved ([`BUNDLED_OSI`]) or is the one
/// content entry ([`CONTENT`]): [`check_bundled`].
const BUNDLED: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
    (
        "kizuna-desktop",
        "Emoji metadata (picker order, shortcodes, skin tones)",
        "Emoji 16.0",
        "Apache-2.0",
        "Apache License 2.0",
        "https://github.com/googlefonts/emoji-metadata",
        "client/ui-kit/assets/emoji/NOTICE-metadata.txt",
    ),
    (
        "kizuna-desktop",
        "Noto Animated Emoji (animations)",
        "fetched 2026-12-10",
        "CC-BY-4.0",
        "Creative Commons Attribution 4.0 International",
        "https://googlefonts.github.io/noto-emoji-animation/",
        "client/ui-kit/assets/emoji/NOTICE-animations.txt",
    ),
    (
        "kizuna-desktop",
        "Noto Color Emoji (emoji images)",
        "2.057",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/googlefonts/noto-emoji",
        "client/ui-kit/assets/emoji/NOTICE-font.txt",
    ),
    (
        "kizuna-desktop",
        "Unicode CLDR (emoji names and keywords)",
        "49",
        "Unicode-3.0",
        "Unicode License v3",
        "https://github.com/unicode-org/cldr",
        "client/ui-kit/assets/emoji/NOTICE-cldr.txt",
    ),
    (
        "kizuna-desktop",
        "Plus Jakarta Sans (font)",
        "2.071",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/tokotype/PlusJakartaSans",
        "client/ui-kit/assets/fonts/PlusJakartaSans-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "Bricolage Grotesque (font)",
        "1.001",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/ateliertriay/bricolage",
        "client/ui-kit/assets/fonts/BricolageGrotesque-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "Space Mono (font)",
        "1.003",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/googlefonts/spacemono",
        "client/ui-kit/assets/fonts/SpaceMono-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "Figtree (font)",
        "2.001",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/erikdkennedy/figtree",
        "client/ui-kit/assets/fonts/Figtree-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "Fraunces (font)",
        "1.003",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/undercasetype/Fraunces",
        "client/ui-kit/assets/fonts/Fraunces-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "DM Mono (font)",
        "1.000",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/googlefonts/dm-mono",
        "client/ui-kit/assets/fonts/DMMono-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "IBM Plex Sans (font)",
        "3.006",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/IBM/plex",
        "client/ui-kit/assets/fonts/IBMPlex-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "IBM Plex Mono (font)",
        "2.005",
        "OFL-1.1",
        "SIL Open Font License 1.1",
        "https://github.com/IBM/plex",
        "client/ui-kit/assets/fonts/IBMPlex-OFL.txt",
    ),
    (
        "kizuna-desktop",
        "Phosphor Icons (icons)",
        "2.1.1",
        "MIT",
        "MIT License",
        "https://github.com/phosphor-icons/core",
        "client/ui-kit/assets/icons/LICENSE",
    ),
    // The local database's C, compiled in from build dependencies, which
    // cargo-about skips (O3): SQLCipher on every OS (sqlcipher-src, pinned
    // by libsqlite3-sys), OpenSSL 3 on Windows and Linux (openssl-src).
    // Their versions follow Cargo.lock by hand.
    (
        "kizuna-desktop",
        "SQLCipher (local database)",
        "4.20.0",
        "BSD-3-Clause",
        "BSD 3-Clause \"New\" or \"Revised\" License",
        "https://github.com/sqlcipher/sqlcipher",
        "client/host-native/licences/SQLCipher-BSD-3-Clause.txt",
    ),
    (
        "kizuna-desktop",
        "OpenSSL (local database's crypto on Windows and Linux)",
        "3.6.3",
        "Apache-2.0",
        "Apache License 2.0",
        "https://github.com/openssl/openssl",
        "client/host-native/licences/OpenSSL-Apache-2.0.txt",
    ),
];

/// OSI-approved licences a bundled asset may carry.
const BUNDLED_OSI: &[&str] = &[
    "Apache-2.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "OFL-1.1",
    "Unicode-3.0",
];

/// The one bundled entry that is content, not software, under a content licence
/// (docs/04 §8.8.1): `(name, SPDX)`.
const CONTENT: (&str, &str) = ("Noto Animated Emoji (animations)", "CC-BY-4.0");

/// Fails if a [`BUNDLED`] entry's licence is neither OSI-approved nor the [`CONTENT`]
/// entry's. Every entry is checked, the skipped desktop's too.
fn check_bundled() -> Result<()> {
    for &(binary, name, _, license, ..) in BUNDLED {
        if !BUNDLED_OSI.contains(&license) && (name, license) != CONTENT {
            bail!("{binary}: bundled {name} carries {license}, which is not OSI-approved");
        }
    }
    Ok(())
}

/// Adds [`BUNDLED`] assets of `binary` to its notices, keeping everything sorted.
fn add_bundled(root: &Path, notices: &mut Notices) -> Result<()> {
    for &(binary, name, version, license, license_name, repository, file) in BUNDLED {
        if binary != notices.binary {
            continue;
        }
        let text = std::fs::read_to_string(root.join(file))
            .with_context(|| format!("reading {file}"))?
            .trim_end()
            .to_owned();
        notices.texts.push(LicenceText {
            id: license.to_owned(),
            name: license_name.to_owned(),
            text,
        });
        notices.crates.push(CrateNotice {
            name: name.to_owned(),
            version: version.to_owned(),
            license: license.to_owned(),
            repository: Some(repository.to_owned()),
            texts: vec![notices.texts.len() - 1],
        });
    }
    notices
        .crates
        .sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(())
}

pub fn run(check: bool) -> Result<bool> {
    check_bundled()?;
    let root = workspace_root()?;
    let generator = generator_version()?;
    let mut ok = true;
    for &(binary, manifest, output) in BINARIES {
        let raw = cargo_about(&root, manifest)?;
        let mut notices = transform(binary, &generator, &raw)?;
        add_bundled(&root, &mut notices)?;
        let json = serde_json::to_string_pretty(&notices)? + "\n";
        let path = root.join(output);
        if check {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            if current == json {
                println!("ok     {output} ({} crates)", notices.crates.len());
            } else {
                println!("STALE  {output}: run `cargo xtask licences` and commit the result");
                ok = false;
            }
        } else {
            std::fs::write(&path, json).with_context(|| format!("writing {output}"))?;
            println!(
                "wrote  {output}: {} crates, {} licence texts",
                notices.crates.len(),
                notices.texts.len()
            );
        }
    }
    Ok(ok)
}

fn generator_version() -> Result<String> {
    let out = Command::new("cargo")
        .args(["about", "--version"])
        .output()
        .context(
            "running cargo-about (install: cargo install cargo-about --locked --features cli)",
        )?;
    if !out.status.success() {
        bail!("cargo-about is not installed (cargo install cargo-about --locked --features cli)");
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn cargo_about(root: &Path, manifest: &str) -> Result<Value> {
    let out = Command::new("cargo")
        .current_dir(root)
        .args([
            "about",
            "generate",
            "--format",
            "json",
            "--offline",
            "--locked",
            "-m",
        ])
        .arg(manifest)
        .output()
        .context("running cargo-about")?;
    if !out.status.success() {
        bail!(
            "cargo-about failed for {manifest}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    serde_json::from_slice(&out.stdout).context("parsing cargo-about JSON")
}

fn is_private(package: &Value) -> bool {
    package["publish"].as_array().is_some_and(Vec::is_empty)
}

/// Reduces cargo-about's JSON to [`Notices`]: third-party crates only, each
/// distinct licence text once, everything sorted so the output is reproducible.
pub fn transform(binary: &str, generator: &str, raw: &Value) -> Result<Notices> {
    let empty = Vec::new();
    // Distinct texts, keyed by (id, text): the licence name and the crates using it.
    let mut texts: BTreeMap<(String, String), (String, Vec<CrateKey>)> = BTreeMap::new();
    for licence in raw["licenses"].as_array().unwrap_or(&empty) {
        let id = licence["id"].as_str().unwrap_or_default().to_owned();
        let name = licence["name"].as_str().unwrap_or_default().to_owned();
        let text = licence["text"]
            .as_str()
            .unwrap_or_default()
            .trim_end()
            .to_owned();
        let entry = texts
            .entry((id, text))
            .or_insert_with(|| (name, Vec::new()));
        for user in licence["used_by"].as_array().unwrap_or(&empty) {
            let krate = &user["crate"];
            if is_private(krate) {
                continue;
            }
            entry.1.push((
                krate["name"].as_str().unwrap_or_default().to_owned(),
                krate["version"].as_str().unwrap_or_default().to_owned(),
            ));
        }
    }
    texts.retain(|_, (_, users)| !users.is_empty());

    let mut text_list = Vec::new();
    let mut texts_by_crate: HashMap<CrateKey, Vec<usize>> = HashMap::new();
    for (index, ((id, text), (name, users))) in texts.into_iter().enumerate() {
        text_list.push(LicenceText { id, name, text });
        for user in users {
            texts_by_crate.entry(user).or_default().push(index);
        }
    }

    let mut crates: Vec<CrateNotice> = raw["crates"]
        .as_array()
        .context("cargo-about JSON has no `crates`")?
        .iter()
        .map(|c| &c["package"])
        .filter(|p| !is_private(p))
        .map(|p| {
            let key = (
                p["name"].as_str().unwrap_or_default().to_owned(),
                p["version"].as_str().unwrap_or_default().to_owned(),
            );
            let mut texts = texts_by_crate.get(&key).cloned().unwrap_or_default();
            texts.sort_unstable();
            texts.dedup();
            CrateNotice {
                license: p["license"].as_str().unwrap_or("(unspecified)").to_owned(),
                repository: p["repository"].as_str().map(str::to_owned),
                name: key.0,
                version: key.1,
                texts,
            }
        })
        .collect();
    crates.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    crates.dedup_by(|a, b| a.name == b.name && a.version == b.version);

    Ok(Notices {
        schema: SCHEMA_VERSION,
        binary: binary.to_owned(),
        generator: generator.to_owned(),
        crates,
        texts: text_list,
    })
}

fn workspace_root() -> Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match manifest_dir.parent() {
        Some(root) if root.join("about.toml").is_file() => Ok(root.to_path_buf()),
        _ => bail!(
            "cannot find the workspace root from {}",
            manifest_dir.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, license: &str, private: bool) -> Value {
        serde_json::json!({
            "name": name, "version": "1.0.0", "license": license,
            "repository": format!("https://example.com/{name}"),
            "publish": if private { serde_json::json!([]) } else { Value::Null },
        })
    }

    #[test]
    fn keeps_third_party_crates_dedups_texts_and_sorts() {
        let raw = serde_json::json!({
            "crates": [
                {"package": package("zeta", "MIT", false)},
                {"package": package("alpha", "MIT OR Apache-2.0", false)},
                {"package": package("kizuna-desktop", "", true)},
            ],
            "licenses": [
                {"id": "MIT", "name": "MIT License", "text": "Copyright A\n\n",
                 "used_by": [{"crate": package("zeta", "MIT", false)},
                             {"crate": package("alpha", "MIT OR Apache-2.0", false)}]},
                {"id": "MIT", "name": "MIT License", "text": "Copyright A",
                 "used_by": [{"crate": package("zeta", "MIT", false)}]},
                {"id": "Apache-2.0", "name": "Apache License 2.0", "text": "Apache text",
                 "used_by": [{"crate": package("kizuna-desktop", "", true)}]},
            ],
        });
        let n = transform("kizuna-desktop", "cargo-about 0.9.3", &raw).unwrap();
        let names: Vec<_> = n.crates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["alpha", "zeta"], "sorted, private crates dropped");
        assert_eq!(
            n.texts.len(),
            1,
            "identical texts stored once; unused texts dropped"
        );
        assert_eq!(n.crates[0].texts, vec![0]);
        assert_eq!(n.crates[1].texts, vec![0]);
        assert_eq!(n.texts[0].text, "Copyright A");
    }

    #[test]
    fn bundled_licences_are_osi_or_the_one_content_entry() {
        check_bundled().unwrap();
        assert!(
            BUNDLED
                .iter()
                .any(|&(_, name, _, license, ..)| (name, license) == CONTENT),
            "the content entry is bundled"
        );
    }
}
