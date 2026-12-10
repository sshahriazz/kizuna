//! `cargo xtask check-boundaries`: layer and naming rules for workspace
//! crates (docs/02-ARCHITECTURE.md §3.2), design tokens and kit components
//! (docs/04-DESIGN-LANGUAGE.md §9.4, §13), and portable crates (ADR 038).
//!
//! The decisive rule: a module never depends on another module, and a client
//! feature never depends on another feature. They interact only via contracts,
//! wired together in an app.
//!
//! Portable crates (`[package.metadata.kizuna] portable = true`: client-core,
//! client-protocol, client-store, client-engine, client-view and rich-text)
//! build for every host, wasm and mobile included: no GPUI, sockets,
//! threads, clock reads or keychain, in their dependencies (`portable`) or
//! in the code they ship, workspace crates they depend on included
//! (`source_scan`). Their `[lints]` copy the workspace's and forbid unwrap,
//! expect, unchecked indexing and panic outside tests (`portable::lints`).
//!
//! The v2 UI crates (`v2::V2_CRATES`: the kit, the Gallery, the desktop app
//! and every feature) spell no raw sizes, colours or durations outside the
//! kit's token layer, animate only in the kit, keep files to 500 lines,
//! never name the active identity (Settings → Appearance and the Gallery
//! aside), cache no theme values in fields, leave the accessibility slot to
//! the kit's press core and name no kit state type (`v2`, docs/CLIENT-WORK.md
//! V1.8).

mod kit;
mod layers;
mod portable;
mod source_scan;
mod v2;
mod workspace;

use std::path::{Path, PathBuf};

use anyhow::Result;

/// Every `.rs` file under `dir`, sorted; none if it does not exist.
fn rust_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// One shipped, test-stripped file of a workspace member.
pub struct ShippedFile {
    /// The member, as Rust spells its name (`kizuna_contract_identity`).
    pub krate: String,
    /// The member's directory, relative and `/`-separated (`client/core`).
    pub dir: String,
    /// The file, relative to the workspace root.
    pub path: String,
    pub file: syn::File,
}

/// The code each workspace member whose directory (relative,
/// `/`-separated) `select` takes ships: its module tree, test code cut, as
/// the portable scan reads it; from `cargo metadata`. Plus the files that
/// could not be read or parsed.
///
/// # Errors
/// `cargo metadata` fails.
pub fn shipped_code(select: impl Fn(&str) -> bool) -> Result<(Vec<ShippedFile>, Vec<String>)> {
    let ws = workspace::load()?;
    let rel = |p: &Path| {
        p.strip_prefix(&ws.root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let mut problems = Vec::new();
    let mut files = Vec::new();
    for m in ws.members.values() {
        let dir = rel(&m.dir);
        if !select(&dir) {
            continue;
        }
        for parsed in source_scan::module_tree(m, &rel, &mut problems) {
            files.push(ShippedFile {
                krate: m.name.replace('-', "_"),
                dir: dir.clone(),
                path: rel(&parsed.path),
                file: parsed.file,
            });
        }
    }
    Ok((files, problems))
}

/// The portable crates' names, sorted, from `cargo metadata`; fails on a
/// malformed `[package.metadata.kizuna]` marker.
pub fn portable_crates() -> Result<Vec<String>> {
    portable::names(&workspace::load()?).map_err(|malformed| {
        anyhow::anyhow!("malformed portable markers:\n  {}", malformed.join("\n  "))
    })
}

pub fn run() -> Result<bool> {
    let ws = workspace::load()?;
    let (mut problems, crates, edges) = layers::check(&ws);
    let (kit_problems, kit) = kit::check(&ws)?;
    problems.extend(kit_problems);
    let (portable_problems, portable) = portable::check(&ws);
    problems.extend(portable_problems);
    problems.extend(portable::lint_problems(&ws)?);
    let (scan_problems, scanned) = source_scan::check(&ws, &portable.shipped_members);
    problems.extend(scan_problems);
    let (v2_problems, v2) = v2::check(&ws, v2::ALLOWED)?;
    problems.extend(v2_problems);

    if problems.is_empty() {
        println!(
            "token check ok: no raw colours in {} client/app source files",
            kit.scanned
        );
        println!(
            "text-style ratchet ok: {} hand-set text styles in features and apps \
             (they only go down)",
            kit.hand_styled
        );
        println!(
            "kit check ok: features and apps compose kit components \
             ({} raw-ok exceptions)",
            kit.excused
        );
        println!(
            "boundaries ok: {crates} workspace crates, {edges} internal dependency edges checked"
        );
        println!(
            "portable ok: {} portable crates ({}): {} normal dependencies and {scanned} \
             shipped source files of {} workspace crates checked; strict lints on",
            portable.crates.len(),
            portable.crates.join(", "),
            portable.dependencies,
            portable.shipped_members.len(),
        );
        println!(
            "v2 ok: {} v2 UI crates ({}): {} files ≤ {} lines; {} shipped files with no raw \
             sizes, colours or durations, animation outside the kit, identity names, cached \
             theme values, press-slot or kit-state names ({} allow-listed)",
            v2.crates.len(),
            v2.crates.join(", "),
            v2.counted,
            v2::MAX_LINES,
            v2.scanned,
            v2::ALLOWED.len(),
        );
        Ok(true)
    } else {
        eprintln!("boundary violations ({}):", problems.len());
        for p in &problems {
            eprintln!("  ✗ {p}");
        }
        Ok(false)
    }
}
