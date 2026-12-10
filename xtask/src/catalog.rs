//! `cargo xtask check-catalog`: `contracts/catalog.toml` stays consistent on
//! its own (docs/design/client-contract.md).
//!
//! The rules that need only the catalog, the ROADMAP and the contract
//! crates, ported from v1's ledger test (archived in
//! `archive/ui-v1/apps/kizuna-desktop/tests/ledger.rs`, rules 2, 4, 5, 6):
//!
//! 1. names are unique, and every reference inside the catalog resolves
//!    (contexts, stores, entities, events, inputs);
//! 2. every slice named exists in the ROADMAP;
//! 3. nothing is scheduled before what it uses: an entry's slice never comes
//!    before (in ROADMAP delivery order) the slice of an entry it uses;
//! 4. nothing structural is dead: every store holds something, every
//!    context owns something, and every entity reaches the client through
//!    another entry (or is marked `protocol = true`);
//! 5. every op name a contract crate spells (`ctx.op` for a catalog context)
//!    is a catalog entry, and one documented as `Command.type` is a command
//!    or query, one documented as `Event.type` an event;
//! 6. what a done slice ships is spelled by a contract const: its commands,
//!    queries and events by name, an HTTP-only command (`http = "/path"`)
//!    and an endpoint with an `http` path by that path ([`consts`]).
//!
//! Whether each entry has a client path, and whether each derived value
//! and local state is read, is coverage, not consistency: `cargo xtask
//! ledger` (`just ledger`) lists it (task T4).

mod consts;
pub(crate) mod model;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use consts::contract_consts;
use model::{Catalog, LOCAL, Named, Roadmap, Wire, contract_names};

/// The workspace root (xtask's parent directory).
///
/// # Errors
/// xtask has no parent directory.
pub fn root() -> Result<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("workspace root")?
        .to_path_buf())
}

/// What the catalog rules read: the catalog, the ROADMAP and the contract
/// crates' consts.
pub struct Loaded {
    pub catalog: Catalog,
    pub roadmap: Roadmap,
    pub names: Vec<Named>,
}

/// Reads and parses the catalog, the ROADMAP and the contract consts.
///
/// # Errors
/// A file can't be read or parsed, or the ROADMAP's slice table was not
/// found.
pub fn load(root: &Path) -> Result<Loaded> {
    let read = |path: &str| {
        std::fs::read_to_string(root.join(path)).with_context(|| format!("reading {path}"))
    };
    let catalog: Catalog = toml::from_str(&read("contracts/catalog.toml")?)
        .context("parsing contracts/catalog.toml")?;
    let roadmap = Roadmap::parse(&read("ROADMAP.md")?)?;
    if roadmap.done.len() < 50 {
        bail!(
            "the ROADMAP slice table was not read ({} slices)",
            roadmap.done.len()
        );
    }
    let names = contract_names(root)?;
    Ok(Loaded {
        catalog,
        roadmap,
        names,
    })
}

pub fn run() -> Result<bool> {
    let Loaded {
        catalog,
        roadmap,
        names,
    } = load(&root()?)?;
    let problems = check(&catalog, &roadmap, &names);
    for p in &problems {
        println!("✗ {p}");
    }
    if problems.is_empty() {
        println!(
            "catalog ok: {} commands, {} events, {} queries, {} endpoints; {} contract-crate op names and {} HTTP paths checked",
            catalog.command.len(),
            catalog.event.len(),
            catalog.query.len(),
            catalog.endpoint.len(),
            names.iter().filter(|n| n.is_op()).count(),
            names.iter().filter(|n| !n.is_op()).count()
        );
    }
    Ok(problems.is_empty())
}

/// Every rule's problems, in rule order.
#[must_use]
pub fn check(c: &Catalog, rm: &Roadmap, names: &[Named]) -> Vec<String> {
    let mut problems = consistent(c);
    problems.extend(slices_exist(c, rm));
    problems.extend(in_delivery_order(c, rm));
    problems.extend(nothing_dead(c));
    problems.extend(contract_names_resolve(c, names));
    problems.extend(contract_consts(c, rm, names));
    problems
}

/// Kind and introducing slice of every named entry (not contexts or stores).
struct Index<'a> {
    entries: BTreeMap<&'a str, (&'static str, &'a str)>,
    dupes: Vec<String>,
}

impl<'a> Index<'a> {
    fn new(c: &'a Catalog) -> Self {
        let mut ix = Self {
            entries: BTreeMap::new(),
            dupes: Vec::new(),
        };
        // The first definition stays, so references to it still resolve and
        // the duplicate is reported once.
        let mut add = |kind: &'static str, name: &'a str, slice: &'a str| {
            if let Some((was, _)) = ix.entries.get(name) {
                ix.dupes
                    .push(format!("{kind} {name} is defined twice (also as {was})"));
            } else {
                ix.entries.insert(name, (kind, slice));
            }
        };
        c.entity
            .iter()
            .for_each(|x| add("entity", &x.name, &x.slice));
        c.derived
            .iter()
            .for_each(|x| add("derived", &x.name, &x.slice));
        c.command
            .iter()
            .for_each(|x| add("command", &x.name, &x.slice));
        c.event.iter().for_each(|x| add("event", &x.name, &x.slice));
        c.query.iter().for_each(|x| add("query", &x.name, &x.slice));
        c.endpoint
            .iter()
            .for_each(|x| add("endpoint", &x.name, &x.slice));
        c.local.iter().for_each(|x| add("local", &x.name, LOCAL));
        ix
    }

    fn is(&self, name: &str, kinds: &[&str]) -> bool {
        self.entries
            .get(name)
            .is_some_and(|(k, _)| kinds.contains(k))
    }

    fn slice(&self, name: &str) -> Option<&'a str> {
        self.entries.get(name).map(|(_, s)| *s)
    }
}

/// Names that appear more than once in `names`.
fn twice<'a>(kind: &str, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names
        .filter(|n| !seen.insert(*n))
        .map(|n| format!("{kind} {n} is defined twice"))
        .collect()
}

/// Rule 1: names are unique and every reference inside the catalog resolves.
#[must_use]
pub fn consistent(c: &Catalog) -> Vec<String> {
    let ix = Index::new(c);
    let mut problems = ix.dupes.clone();
    problems.extend(twice("context", c.context.iter().map(|x| x.name.as_str())));
    problems.extend(twice("store", c.store.iter().map(|x| x.name.as_str())));
    let contexts: BTreeSet<&str> = c.context.iter().map(|x| x.name.as_str()).collect();
    let stores: BTreeSet<&str> = c.store.iter().map(|x| x.name.as_str()).collect();
    let mut need = |ok: bool, msg: String| {
        if !ok {
            problems.push(msg);
        }
    };
    for (kind, name, ctx) in c
        .entity
        .iter()
        .map(|x| ("entity", &x.name, &x.context))
        .chain(c.command.iter().map(|x| ("command", &x.name, &x.context)))
        .chain(c.event.iter().map(|x| ("event", &x.name, &x.context)))
        .chain(c.query.iter().map(|x| ("query", &x.name, &x.context)))
        .chain(c.endpoint.iter().map(|x| ("endpoint", &x.name, &x.context)))
    {
        need(
            contexts.contains(ctx.as_str()),
            format!("{kind} {name}: unknown context {ctx}"),
        );
    }
    for (kind, name, store) in c
        .entity
        .iter()
        .map(|x| ("entity", &x.name, &x.store))
        .chain(c.derived.iter().map(|x| ("derived", &x.name, &x.store)))
        .chain(c.local.iter().map(|x| ("local", &x.name, &x.store)))
    {
        need(
            stores.contains(store.as_str()),
            format!("{kind} {name}: unknown store {store}"),
        );
    }
    for x in &c.derived {
        for i in &x.inputs {
            let ok = ix.is(i, &["entity", "derived", "local"]);
            need(ok, format!("derived {}: unknown input {i}", x.name));
        }
    }
    for x in &c.command {
        for e in &x.changes {
            let ok = ix.is(e, &["entity"]);
            need(
                ok,
                format!("command {}: changes unknown entity {e}", x.name),
            );
        }
        for e in &x.emits {
            let ok = ix.is(e, &["event"]);
            need(ok, format!("command {}: emits unknown event {e}", x.name));
        }
    }
    for x in &c.event {
        let ok = ix.is(&x.updates, &["entity"]);
        need(
            ok,
            format!("event {}: updates unknown entity {}", x.name, x.updates),
        );
    }
    for x in &c.query {
        for e in &x.returns {
            let ok = ix.is(e, &["entity"]);
            need(ok, format!("query {}: returns unknown entity {e}", x.name));
        }
    }
    problems
}

/// Rule 2: every slice the catalog names is a ROADMAP slice (or `local`).
#[must_use]
pub fn slices_exist(c: &Catalog, rm: &Roadmap) -> Vec<String> {
    Index::new(c)
        .entries
        .iter()
        .filter(|(_, (_, s))| *s != LOCAL && !rm.done.contains_key(*s))
        .map(|(name, (kind, s))| format!("{kind} {name}: slice {s} is not in the ROADMAP"))
        .collect()
}

/// Rule 3: nothing is introduced before what it uses, in delivery order.
#[must_use]
pub fn in_delivery_order(c: &Catalog, rm: &Roadmap) -> Vec<String> {
    let ix = Index::new(c);
    // `local` needs no server, so it is there from the start.
    let pos = |s: &str| match s {
        LOCAL => 0,
        _ => rm.position.get(s).copied().unwrap_or(usize::MAX),
    };
    let mut problems = Vec::new();
    let mut uses = |who: String, at: &str, used: &[&String]| {
        for n in used {
            if let Some(s) = ix.slice(n)
                && pos(s) > pos(at)
            {
                problems.push(format!(
                    "{who} (slice {at}) uses {n}, which only arrives in slice {s}"
                ));
            }
        }
    };
    for x in &c.derived {
        let used: Vec<&String> = x.inputs.iter().collect();
        uses(format!("derived {}", x.name), &x.slice, &used);
    }
    for x in &c.command {
        let used: Vec<&String> = x.changes.iter().chain(&x.emits).collect();
        uses(format!("command {}", x.name), &x.slice, &used);
    }
    for x in &c.event {
        uses(format!("event {}", x.name), &x.slice, &[&x.updates]);
    }
    for x in &c.query {
        let used: Vec<&String> = x.returns.iter().collect();
        uses(format!("query {}", x.name), &x.slice, &used);
    }
    problems
}

/// Rule 4: every store holds an entity, derived value or local state; every
/// context owns an entity, command, query or endpoint; and every entity
/// reaches the client through another entry (a query returns it, an event
/// updates it, a command changes it, a derived value reads it) or is marked
/// `protocol = true`. An entity none of those touch can't be on any screen.
#[must_use]
pub fn nothing_dead(c: &Catalog) -> Vec<String> {
    let reached: BTreeSet<&str> = c
        .query
        .iter()
        .flat_map(|x| &x.returns)
        .chain(c.event.iter().map(|x| &x.updates))
        .chain(c.command.iter().flat_map(|x| &x.changes))
        .chain(c.derived.iter().flat_map(|x| &x.inputs))
        .map(String::as_str)
        .collect();
    let entities = c
        .entity
        .iter()
        .filter(|e| !e.protocol && !reached.contains(e.name.as_str()))
        .map(|e| {
            format!(
                "entity {}: no query returns it, no event updates it, no command changes it, no derived value reads it (and not protocol = true)",
                e.name
            )
        });
    let held: BTreeSet<&str> = c
        .entity
        .iter()
        .map(|e| e.store.as_str())
        .chain(c.derived.iter().map(|d| d.store.as_str()))
        .chain(c.local.iter().map(|l| l.store.as_str()))
        .collect();
    let owned: BTreeSet<&str> = c
        .entity
        .iter()
        .map(|e| e.context.as_str())
        .chain(c.command.iter().map(|x| x.context.as_str()))
        .chain(c.query.iter().map(|x| x.context.as_str()))
        .chain(c.endpoint.iter().map(|x| x.context.as_str()))
        .collect();
    let stores = c
        .store
        .iter()
        .filter(|s| !held.contains(s.name.as_str()))
        .map(|s| {
            format!(
                "store {}: holds no entity, derived value or local state",
                s.name
            )
        });
    let contexts = c
        .context
        .iter()
        .filter(|x| !owned.contains(x.name.as_str()))
        .map(|x| format!("context {}: owns nothing in the catalog", x.name));
    stores.chain(contexts).chain(entities).collect()
}

/// Rule 5: the op names the contract crates spell are catalog entries of
/// the right kind.
#[must_use]
pub fn contract_names_resolve(c: &Catalog, names: &[Named]) -> Vec<String> {
    let ix = Index::new(c);
    let contexts: BTreeSet<&str> = c.context.iter().map(|x| x.name.as_str()).collect();
    let mut problems = Vec::new();
    for n in names.iter().filter(|n| n.is_op()) {
        let Some((ctx, _)) = n.value.split_once('.') else {
            continue;
        };
        // Other dotted names (audit actions such as `member.banned`) are not
        // ops on the client contract.
        if !contexts.contains(ctx) {
            continue;
        }
        let (want, what): (&[&str], &str) = match n.wire {
            Some(Wire::Command) => (&["command", "query"], "a command or query"),
            Some(Wire::Event) => (&["event"], "an event"),
            None => (
                &["command", "query", "event", "endpoint"],
                "a command, query, event or endpoint",
            ),
        };
        if !ix.is(&n.value, want) {
            let found = match ix.entries.get(n.value.as_str()) {
                Some((kind, _)) => format!("the catalog has it as {kind}"),
                None => "the catalog doesn't define it".to_owned(),
            };
            problems.push(format!("{}: {} should be {what}; {found}", n.at, n.value));
        }
    }
    problems
}
