//! `cargo xtask ledger` (`just ledger`): the catalog's coverage in the v2
//! client (docs/CLIENT-WORK.md V1.8, task T4).
//!
//! v1's ledger checked each mock screen against the catalog; v2 has no
//! screens yet, so the ledger asks what the client code and the plan say:
//!
//! 1. **Client paths** ([`coverage`]): which catalog entries the shipped
//!    client code has a path for: commands, queries and events through
//!    their contract consts, HTTP-only commands and endpoints through their
//!    `http` path's const, entities, derived values and local state through
//!    a doc-comment tag (``the catalog's `X` ``).
//! 2. **Read:** which derived values and local state nothing reads yet (no
//!    client path, and no other derived value takes them as an input).
//! 3. **The inventory** ([`inventory`]): which screen-inventory items have
//!    a v2 phase (`docs/design/inventory-v2.toml`).
//!
//! **Listed, not failed:** the gaps in 1–3 are planned work (C3.9 and
//! C19–C25 bring the whole catalog into the client, V0.3 gives every
//! inventory item its phase), so the ledger lists them and exits 0.
//! **Failed:** broken data: a client file that can't be scanned, a doc tag
//! naming nothing in the catalog, an inventory phase that is not a plan
//! step, a screen listed twice or not in the inventory. Consistency of the
//! catalog itself (and what done slices must have) is `check-catalog`'s.
//!
//! Client code is the shipped code (module tree, test code cut) of the
//! crates under `client/` and `features/` and of `apps/kizuna-desktop`;
//! contract functions come from the crates under `contracts/`.

mod coverage;
mod inventory;
mod mentions;
mod report;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context as _, Result};

use crate::boundaries::{self, ShippedFile};
use crate::catalog;
use coverage::ClientFile;

/// The inventory, its v2 phases and the plan whose steps they name.
const INVENTORY: &str = "docs/design/screen-inventory.md";
const PHASES: &str = "docs/design/inventory-v2.toml";
const PLAN: &str = "docs/CLIENT-WORK.md";

/// Whether the crate at `dir` (relative) is client code.
#[must_use]
pub fn is_client(dir: &str) -> bool {
    let under = |parent: &str| {
        dir.strip_prefix(parent)
            .is_some_and(|name| !name.is_empty() && !name.contains('/'))
    };
    under("client/") || under("features/") || dir == "apps/kizuna-desktop"
}

pub fn run() -> Result<bool> {
    let root = catalog::root()?;
    let loaded = catalog::load(&root)?;
    let (shipped, mut problems) =
        boundaries::shipped_code(|dir| is_client(dir) || dir.starts_with("contracts/"))?;
    let (contracts, client): (Vec<&ShippedFile>, Vec<&ShippedFile>) = shipped
        .iter()
        .partition(|f| f.dir.starts_with("contracts/"));
    let fns: Vec<_> = contracts
        .iter()
        .flat_map(|f| mentions::functions(&f.krate, &f.file))
        .collect();
    let crates: BTreeSet<&str> = client.iter().map(|f| f.krate.as_str()).collect();
    let files: Vec<ClientFile> = client
        .iter()
        .map(|f| ClientFile {
            path: f.path.clone(),
            mentions: mentions::mentions(&f.file),
        })
        .collect();
    let (entries, tag_problems) = coverage::coverage(&loaded.catalog, &loaded.names, &fns, &files);
    problems.extend(tag_problems);
    let inv = inventory_report(&root)?;
    problems.extend(inv.problems.iter().cloned());

    for line in report::lines(&entries, &loaded.roadmap, &inv, crates.len(), files.len()) {
        println!("{line}");
    }
    if problems.is_empty() {
        println!("ledger ok: the gaps above are planned work; nothing is broken");
    } else {
        println!("ledger problems ({}):", problems.len());
        for p in &problems {
            println!("  ✗ {p}");
        }
    }
    Ok(problems.is_empty())
}

/// The inventory's phases, from its three files.
fn inventory_report(root: &Path) -> Result<inventory::Report> {
    let read = |path: &str| {
        std::fs::read_to_string(root.join(path)).with_context(|| format!("reading {path}"))
    };
    let items = inventory::items(&read(INVENTORY)?);
    anyhow::ensure!(
        items.len() > 100,
        "the screen inventory's tables were not read ({} items)",
        items.len()
    );
    let phases: inventory::Phases =
        toml::from_str(&read(PHASES)?).with_context(|| format!("parsing {PHASES}"))?;
    let steps = inventory::steps(&read(PLAN)?);
    anyhow::ensure!(
        steps.len() > 20,
        "the plan's steps were not read ({} steps)",
        steps.len()
    );
    Ok(inventory::check(&items, &phases, &steps))
}
