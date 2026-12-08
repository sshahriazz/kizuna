//! The mock-to-live transition ledger: nothing lost, nothing defined twice.
//!
//! Every screen was built against mock data first (slices 1.10 and 1.11).
//! Wiring them to the server, slice by slice, must neither lose a feature
//! the mock shows nor define the same data or command twice. Two files hold
//! the plan, and this test keeps them honest:
//!
//! - `contracts/catalog.toml`: every entity (one owning store, one owning
//!   context), derived value (defined once, reused by every screen), command,
//!   event (updates exactly one entity), query, endpoint and client-only
//!   (local) state, each with the slice that introduces it.
//! - `apps/kizuna-desktop/ledger.toml`: every item and part of the screen
//!   inventory (software design §6.3), with the slice that makes it real,
//!   what it reads, sends and queries, and its status (`mock`, `store`:
//!   reads stores fed by the backend, `live`: the server delivers it).
//!
//! The rules, one test each:
//!
//! 1. every inventory key has exactly one ledger entry, and no entry is stale;
//! 2. catalog names are unique and every reference inside it resolves;
//! 3. every ledger reference resolves to a catalog entry;
//! 4. every slice named exists in the ROADMAP;
//! 5. nothing becomes real before its data: an item's slice never comes
//!    before (in delivery order) the slice of anything it uses, and the same
//!    holds inside the catalog;
//! 6. nothing in the catalog is dead: each entry is used by an item, an
//!    extra or another entry, or is marked `protocol = true`;
//! 7. a slice marked done in the ROADMAP has all its items live;
//! 8. direct reads of mock data only go down (`mock-reads.toml`);
//! 9. `docs/design/transition-ledger.md` is current. `UPDATE=1 just ledger`
//!    rewrites it and records lower mock-read counts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use kizuna_desktop::screens;
use serde::Deserialize;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("reading {path}: {e}"))
}

fn updating() -> bool {
    std::env::var_os("KIZUNA_UPDATE_SNAPSHOTS").is_some_and(|v| !v.is_empty())
}

// ── The files ─────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    #[serde(default)]
    context: Vec<Context>,
    #[serde(default)]
    store: Vec<Store>,
    #[serde(default)]
    entity: Vec<Entity>,
    #[serde(default)]
    derived: Vec<Derived>,
    #[serde(default)]
    command: Vec<CommandDef>,
    #[serde(default)]
    event: Vec<EventDef>,
    #[serde(default)]
    query: Vec<Query>,
    #[serde(default)]
    endpoint: Vec<Endpoint>,
    #[serde(default)]
    local: Vec<Local>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    name: String,
    #[allow(dead_code)]
    owns: String,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Store {
    name: String,
    #[allow(dead_code)]
    purpose: String,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entity {
    name: String,
    context: String,
    store: String,
    slice: String,
    #[serde(default)]
    #[allow(dead_code)]
    fields: Vec<String>,
    #[serde(default)]
    protocol: bool,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Derived {
    name: String,
    store: String,
    inputs: Vec<String>,
    slice: String,
    #[allow(dead_code)]
    definition: String,
    #[serde(default)]
    protocol: bool,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandDef {
    name: String,
    context: String,
    slice: String,
    #[serde(default)]
    changes: Vec<String>,
    #[serde(default)]
    emits: Vec<String>,
    #[allow(dead_code)]
    idempotent: bool,
    #[serde(default)]
    protocol: bool,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventDef {
    name: String,
    context: String,
    slice: String,
    updates: String,
    // Accepted for symmetry; events need no use check (see rule 6).
    #[serde(default)]
    #[allow(dead_code)]
    protocol: bool,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    name: String,
    context: String,
    slice: String,
    returns: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    paging: String,
    #[serde(default)]
    protocol: bool,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    name: String,
    context: String,
    slice: String,
    #[allow(dead_code)]
    purpose: String,
    #[serde(default)]
    protocol: bool,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Local {
    name: String,
    store: String,
    #[allow(dead_code)]
    purpose: String,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    #[serde(default)]
    item: Vec<Entry>,
    #[serde(default)]
    extra: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    key: String,
    slice: String,
    #[serde(default)]
    reads: Vec<String>,
    #[serde(default)]
    sends: Vec<String>,
    #[serde(default)]
    queries: Vec<String>,
    #[serde(default)]
    endpoints: Vec<String>,
    status: String,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
}

/// Slice id for things that never touch the server.
const LOCAL: &str = "local";
const STATUSES: [&str; 3] = ["mock", "store", "live"];

fn catalog() -> Catalog {
    toml::from_str(&read("contracts/catalog.toml")).expect("contracts/catalog.toml")
}

fn ledger() -> Ledger {
    toml::from_str(&read("apps/kizuna-desktop/ledger.toml"))
        .expect("apps/kizuna-desktop/ledger.toml")
}

/// Every inventory key, in §6.3 order: each item, then its parts.
fn inventory_keys() -> Vec<String> {
    let items = screens::inventory(&read("docs/01-SOFTWARE-DESIGN.md"));
    assert!(items.len() > 50, "the §6.3 table was not found or not read");
    let mut keys = Vec::new();
    for item in &items {
        keys.push(item.key());
        keys.extend(item.parts.iter().map(|p| item.part_key(p)));
    }
    keys
}

// ── The ROADMAP: slices, their status, the delivery order ──────────────────

struct Roadmap {
    /// Slice id → done?
    done: BTreeMap<String, bool>,
    /// Slice id → position in the delivery order (0 = first).
    position: BTreeMap<String, usize>,
    /// Slice id → title.
    title: BTreeMap<String, String>,
}

fn slice_id(cell: &str) -> Option<&str> {
    let (a, b) = cell.split_once('.')?;
    (!a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit()))
    .then_some(cell)
}

fn roadmap() -> Roadmap {
    let text = read("ROADMAP.md");
    let mut done = BTreeMap::new();
    let mut title = BTreeMap::new();
    let mut table_order = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        // | status | id | title | …
        if cells.len() > 4
            && let Some(id) = slice_id(cells[2])
        {
            done.insert(id.to_owned(), cells[1].contains('✅'));
            title.insert(id.to_owned(), cells[3].replace("**", ""));
            table_order.push(id.to_owned());
        }
    }
    assert!(done.len() > 50, "ROADMAP slice table not read");

    // Done slices first, then the milestones' "Slices, in order" chains,
    // then everything else in table order.
    let mut order: Vec<String> = table_order.iter().filter(|id| done[*id]).cloned().collect();
    let delivery = text
        .split("## Delivery order")
        .nth(1)
        .and_then(|s| s.split("\n## ").next())
        .expect("ROADMAP has a Delivery order section");
    for line in delivery.lines().filter(|l| l.contains('→')) {
        let chain = line.split('|').nth(3).unwrap_or_default();
        for id in chain.split('→').filter_map(|s| slice_id(s.trim())) {
            if !order.iter().any(|o| o == id) {
                order.push(id.to_owned());
            }
        }
    }
    for id in &table_order {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    let position = order
        .iter()
        .enumerate()
        .map(|(i, id)| (id.clone(), i))
        .collect();
    Roadmap {
        done,
        position,
        title,
    }
}

// ── Indexes over the catalog ──────────────────────────────────────────────

/// Kind and introducing slice of every catalog name.
struct Index {
    slice: BTreeMap<String, (&'static str, String)>,
}

fn index(c: &Catalog) -> (Index, Vec<String>) {
    let mut slice = BTreeMap::new();
    let mut dupes = Vec::new();
    let mut add = |kind: &'static str, name: &str, s: &str| {
        if slice
            .insert(name.to_owned(), (kind, s.to_owned()))
            .is_some()
        {
            dupes.push(format!(
                "{kind} {name} is defined twice (or shares a name with another entry)"
            ));
        }
    };
    for e in &c.entity {
        add("entity", &e.name, &e.slice);
    }
    for d in &c.derived {
        add("derived", &d.name, &d.slice);
    }
    for x in &c.command {
        add("command", &x.name, &x.slice);
    }
    for x in &c.event {
        add("event", &x.name, &x.slice);
    }
    for x in &c.query {
        add("query", &x.name, &x.slice);
    }
    for x in &c.endpoint {
        add("endpoint", &x.name, &x.slice);
    }
    for x in &c.local {
        add("local", &x.name, LOCAL);
    }
    (Index { slice }, dupes)
}

fn report(problems: &[String], what: &str) {
    assert!(problems.is_empty(), "{what}:\n  {}", problems.join("\n  "));
}

// ── 1. coverage ───────────────────────────────────────────────────────────

#[test]
fn every_inventory_key_has_exactly_one_ledger_entry() {
    let keys = inventory_keys();
    let ledger = ledger();
    let mut problems = Vec::new();
    let mut seen = BTreeMap::<&str, usize>::new();
    for e in &ledger.item {
        *seen.entry(&e.key).or_default() += 1;
    }
    for key in &keys {
        match seen.get(key.as_str()) {
            None => problems.push(format!("missing: \"{key}\"")),
            Some(n) if *n > 1 => problems.push(format!("{n} entries: \"{key}\"")),
            Some(_) => {}
        }
    }
    let known: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    for e in &ledger.item {
        if !known.contains(e.key.as_str()) {
            problems.push(format!("stale (not in §6.3): \"{}\"", e.key));
        }
    }
    report(&problems, "ledger.toml and the inventory (§6.3) disagree");
}

// ── 2. the catalog is consistent ──────────────────────────────────────────

#[test]
fn catalog_names_are_unique_and_its_references_resolve() {
    let c = catalog();
    let (ix, mut problems) = index(&c);
    let contexts: BTreeSet<&str> = c.context.iter().map(|x| x.name.as_str()).collect();
    let stores: BTreeSet<&str> = c.store.iter().map(|x| x.name.as_str()).collect();
    let is =
        |name: &str, kinds: &[&str]| ix.slice.get(name).is_some_and(|(k, _)| kinds.contains(k));
    let mut need = |ok: bool, msg: String| {
        if !ok {
            problems.push(msg);
        }
    };
    for x in &c.entity {
        need(
            contexts.contains(x.context.as_str()),
            format!("entity {}: unknown context {}", x.name, x.context),
        );
        need(
            stores.contains(x.store.as_str()),
            format!("entity {}: unknown store {}", x.name, x.store),
        );
    }
    for x in &c.derived {
        need(
            stores.contains(x.store.as_str()),
            format!("derived {}: unknown store {}", x.name, x.store),
        );
        for i in &x.inputs {
            need(
                is(i, &["entity", "derived", "local"]),
                format!("derived {}: unknown input {i}", x.name),
            );
        }
    }
    for x in &c.command {
        need(
            contexts.contains(x.context.as_str()),
            format!("command {}: unknown context {}", x.name, x.context),
        );
        for e in &x.changes {
            need(
                is(e, &["entity"]),
                format!("command {}: changes unknown entity {e}", x.name),
            );
        }
        for e in &x.emits {
            need(
                is(e, &["event"]),
                format!("command {}: emits unknown event {e}", x.name),
            );
        }
    }
    for x in &c.event {
        need(
            contexts.contains(x.context.as_str()),
            format!("event {}: unknown context {}", x.name, x.context),
        );
        need(
            is(&x.updates, &["entity"]),
            format!("event {}: updates unknown entity {}", x.name, x.updates),
        );
    }
    for x in &c.query {
        need(
            contexts.contains(x.context.as_str()),
            format!("query {}: unknown context {}", x.name, x.context),
        );
        for e in &x.returns {
            need(
                is(e, &["entity"]),
                format!("query {}: returns unknown entity {e}", x.name),
            );
        }
    }
    for x in &c.endpoint {
        need(
            contexts.contains(x.context.as_str()),
            format!("endpoint {}: unknown context {}", x.name, x.context),
        );
    }
    for x in &c.local {
        need(
            stores.contains(x.store.as_str()),
            format!("local {}: unknown store {}", x.name, x.store),
        );
    }
    report(&problems, "contracts/catalog.toml is inconsistent");
}

// ── 3. the ledger's references resolve ────────────────────────────────────

#[test]
fn ledger_references_resolve_to_the_catalog() {
    let c = catalog();
    let (ix, _) = index(&c);
    let ledger = ledger();
    let mut problems = Vec::new();
    for e in ledger.item.iter().chain(&ledger.extra) {
        let check = |names: &[String], kinds: &[&str], what: &str, problems: &mut Vec<String>| {
            for n in names {
                if !ix.slice.get(n).is_some_and(|(k, _)| kinds.contains(k)) {
                    problems.push(format!(
                        "\"{}\": {what} {n} is not in the catalog (as {})",
                        e.key,
                        kinds.join(" or ")
                    ));
                }
            }
        };
        check(
            &e.reads,
            &["entity", "derived", "local"],
            "reads",
            &mut problems,
        );
        check(&e.sends, &["command"], "sends", &mut problems);
        check(&e.queries, &["query"], "queries", &mut problems);
        check(&e.endpoints, &["endpoint"], "uses endpoint", &mut problems);
        if !STATUSES.contains(&e.status.as_str()) {
            problems.push(format!(
                "\"{}\": status \"{}\" is not one of {STATUSES:?}",
                e.key, e.status
            ));
        }
    }
    report(
        &problems,
        "ledger.toml references what the catalog doesn't define",
    );
}

// ── 4. slices exist ───────────────────────────────────────────────────────

#[test]
fn every_slice_named_exists_in_the_roadmap() {
    let rm = roadmap();
    let c = catalog();
    let (ix, _) = index(&c);
    let ledger = ledger();
    let mut problems = Vec::new();
    for (name, (kind, s)) in &ix.slice {
        if s != LOCAL && !rm.done.contains_key(s) {
            problems.push(format!(
                "catalog {kind} {name}: slice {s} is not in the ROADMAP"
            ));
        }
    }
    for e in ledger.item.iter().chain(&ledger.extra) {
        if e.slice != LOCAL && !rm.done.contains_key(&e.slice) {
            problems.push(format!(
                "\"{}\": slice {} is not in the ROADMAP",
                e.key, e.slice
            ));
        }
    }
    report(&problems, "unknown slices");
}

// ── 5. nothing becomes real before its data ───────────────────────────────

#[test]
fn nothing_is_scheduled_before_what_it_uses() {
    let rm = roadmap();
    let c = catalog();
    let (ix, _) = index(&c);
    let ledger = ledger();
    // `local` needs no server, so it is available from the start.
    let pos = |s: &str| {
        if s == LOCAL {
            0
        } else {
            rm.position.get(s).copied().unwrap_or(usize::MAX)
        }
    };
    let slice_of = |name: &str| ix.slice.get(name).map(|(_, s)| s.clone());
    let mut problems = Vec::new();
    let before = |who: String, at: &str, uses: &str| -> Option<String> {
        let s = slice_of(uses)?;
        (pos(&s) > pos(at))
            .then(|| format!("{who} (slice {at}) uses {uses}, which only arrives in slice {s}"))
    };
    for e in ledger.item.iter().chain(&ledger.extra) {
        if e.slice == LOCAL {
            // A local item may only use local state.
            for n in e
                .reads
                .iter()
                .chain(&e.sends)
                .chain(&e.queries)
                .chain(&e.endpoints)
            {
                if slice_of(n).is_some_and(|s| s != LOCAL) {
                    problems.push(format!(
                        "\"{}\" is marked local but uses {n}, which needs the server",
                        e.key
                    ));
                }
            }
            continue;
        }
        for n in e
            .reads
            .iter()
            .chain(&e.sends)
            .chain(&e.queries)
            .chain(&e.endpoints)
        {
            problems.extend(before(format!("\"{}\"", e.key), &e.slice, n));
        }
    }
    for d in &c.derived {
        for i in &d.inputs {
            problems.extend(before(format!("derived {}", d.name), &d.slice, i));
        }
    }
    for x in &c.command {
        for n in x.changes.iter().chain(&x.emits) {
            problems.extend(before(format!("command {}", x.name), &x.slice, n));
        }
    }
    for x in &c.event {
        problems.extend(before(format!("event {}", x.name), &x.slice, &x.updates));
    }
    for x in &c.query {
        for n in &x.returns {
            problems.extend(before(format!("query {}", x.name), &x.slice, n));
        }
    }
    report(
        &problems,
        "scheduled before the data it needs (in ROADMAP delivery order)",
    );
}

// ── 6. nothing in the catalog is dead ─────────────────────────────────────

#[test]
fn every_catalog_entry_is_used() {
    let c = catalog();
    let ledger = ledger();
    let mut used = BTreeSet::<&str>::new();
    for e in ledger.item.iter().chain(&ledger.extra) {
        used.extend(
            e.reads
                .iter()
                .chain(&e.sends)
                .chain(&e.queries)
                .chain(&e.endpoints)
                .map(String::as_str),
        );
    }
    for d in &c.derived {
        used.extend(d.inputs.iter().map(String::as_str));
    }
    for x in &c.command {
        used.extend(x.changes.iter().chain(&x.emits).map(String::as_str));
    }
    for x in &c.event {
        used.insert(&x.updates);
    }
    for x in &c.query {
        used.extend(x.returns.iter().map(String::as_str));
    }
    let mut problems = Vec::new();
    let mut check = |kind: &str, name: &str, protocol: bool| {
        if !protocol && !used.contains(name) {
            problems.push(format!("{kind} {name}: used by nothing (no item, extra or other entry; not protocol = true)"));
        }
    };
    for x in &c.entity {
        check("entity", &x.name, x.protocol);
    }
    for x in &c.derived {
        check("derived", &x.name, x.protocol);
    }
    for x in &c.command {
        check("command", &x.name, x.protocol);
    }
    // An event nobody emits is still live: the server pushes it on its own
    // (e.g. presence). It is dead only if it updates nothing anyone reads,
    // which the entity check above covers.
    for x in &c.query {
        check("query", &x.name, x.protocol);
    }
    for x in &c.endpoint {
        check("endpoint", &x.name, x.protocol);
    }
    for x in &c.local {
        check("local", &x.name, false);
    }
    let stores: BTreeSet<&str> = c
        .entity
        .iter()
        .map(|e| e.store.as_str())
        .chain(c.derived.iter().map(|d| d.store.as_str()))
        .chain(c.local.iter().map(|l| l.store.as_str()))
        .collect();
    for s in &c.store {
        if !stores.contains(s.name.as_str()) {
            problems.push(format!(
                "store {}: holds no entity, derived value or local state",
                s.name
            ));
        }
    }
    let contexts: BTreeSet<&str> = c
        .entity
        .iter()
        .map(|e| e.context.as_str())
        .chain(c.command.iter().map(|x| x.context.as_str()))
        .chain(c.query.iter().map(|x| x.context.as_str()))
        .chain(c.endpoint.iter().map(|x| x.context.as_str()))
        .collect();
    for x in &c.context {
        if !contexts.contains(x.name.as_str()) {
            problems.push(format!("context {}: owns nothing in the catalog", x.name));
        }
    }
    report(&problems, "dead catalog entries");
}

// ── 7. done slices are live ───────────────────────────────────────────────

#[test]
fn done_slices_have_all_their_items_live() {
    let rm = roadmap();
    let ledger = ledger();
    let problems: Vec<String> = ledger
        .item
        .iter()
        .chain(&ledger.extra)
        .filter(|e| {
            e.slice != LOCAL
                && rm.done.get(&e.slice).copied().unwrap_or(false)
                && e.status != "live"
        })
        .map(|e| {
            format!(
                "\"{}\": slice {} is done but the item is {}",
                e.key, e.slice, e.status
            )
        })
        .collect();
    report(
        &problems,
        "a slice is marked done in the ROADMAP while its items aren't live",
    );
}

// ── 8. direct mock reads only go down ─────────────────────────────────────

/// Where screens live; their direct uses of mock data are counted.
const SCREEN_SOURCES: [&str; 2] = ["apps/kizuna-desktop/src", "features"];

/// Files that ARE the mock or test it, so they don't count.
fn is_mock_or_test(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    name == "mock.rs"
        || name == "tests.rs"
        || name.ends_with("_tests.rs")
        || path.components().any(|c| c.as_os_str() == "tests")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Repo-relative file → number of `mock::` uses (paths, imports) in it.
fn mock_reads() -> BTreeMap<String, usize> {
    let mut files = Vec::new();
    for dir in SCREEN_SOURCES {
        rust_files(&root().join(dir), &mut files);
    }
    let base = root().canonicalize().expect("repo root");
    let mut counts = BTreeMap::new();
    for path in files.into_iter().filter(|p| !is_mock_or_test(p)) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let n = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .map(|l| l.matches("mock::").count())
            .sum::<usize>();
        if n > 0 {
            let rel = path
                .canonicalize()
                .expect("file")
                .strip_prefix(&base)
                .expect("inside repo")
                .to_string_lossy()
                .into_owned();
            counts.insert(rel, n);
        }
    }
    counts
}

const MOCK_READS: &str = "apps/kizuna-desktop/mock-reads.toml";

fn render_mock_reads(counts: &BTreeMap<String, usize>) -> String {
    let mut s = String::from(
        "# Direct uses of mock data (`mock::`) in screen code, per file. Generated by\n\
         # `UPDATE=1 just ledger`; the ledger test fails if any count goes UP: route new\n\
         # data through a store instead (docs/design/transition-ledger.md).\n\n",
    );
    for (file, n) in counts {
        let _ = writeln!(s, "\"{file}\" = {n}");
    }
    s
}

#[test]
fn direct_mock_reads_only_go_down() {
    let now = mock_reads();
    let recorded: BTreeMap<String, usize> = std::fs::read_to_string(root().join(MOCK_READS))
        .ok()
        .map(|t| toml::from_str(&t).expect("mock-reads.toml"))
        .unwrap_or_default();
    let mut up = Vec::new();
    for (file, n) in &now {
        let was = recorded.get(file).copied().unwrap_or(0);
        if *n > was {
            up.push(format!("{file}: {was} → {n}"));
        }
    }
    // UPDATE records lower counts (progress), or the very first baseline;
    // it never records an increase.
    if updating() && (up.is_empty() || recorded.is_empty()) {
        std::fs::write(root().join(MOCK_READS), render_mock_reads(&now))
            .expect("writing mock-reads.toml");
        return;
    }
    report(
        &up,
        "more direct mock reads than recorded: read the data from a store instead",
    );
    assert!(
        now == recorded,
        "{MOCK_READS} is out of date (counts went down: good): run `UPDATE=1 just ledger`"
    );
}

// ── 9. the generated overview is current ──────────────────────────────────

const OVERVIEW: &str = "docs/design/transition-ledger.md";

fn overview() -> String {
    let rm = roadmap();
    let c = catalog();
    let (ix, _) = index(&c);
    let ledger = ledger();
    let mut s = String::new();
    let _ = writeln!(s, "# Transition ledger: from mock to live\n");
    let _ = writeln!(
        s,
        "Generated by `cargo test -p kizuna-desktop --test ledger` from `contracts/catalog.toml`, `apps/kizuna-desktop/ledger.toml` and the ROADMAP; `UPDATE=1 just ledger` rewrites it. Don't edit it by hand. The rules it enforces are at the top of `apps/kizuna-desktop/tests/ledger.rs`; the method is in [the client contract](client-contract.md).\n"
    );
    let count = |st: &str| ledger.item.iter().filter(|e| e.status == st).count();
    let _ = writeln!(
        s,
        "**Progress:** {} of {} inventory items and parts live · {} on stores (mock backend) · {} on mock data. Catalog: {} entities, {} derived values, {} commands, {} events, {} queries, {} endpoints, {} local.\n",
        count("live"),
        ledger.item.len(),
        count("store"),
        count("mock"),
        c.entity.len(),
        c.derived.len(),
        c.command.len(),
        c.event.len(),
        c.query.len(),
        c.endpoint.len(),
        c.local.len()
    );

    // Per slice, in delivery order.
    let _ = writeln!(s, "## By slice, in delivery order\n");
    let _ = writeln!(s, "| Slice | Makes real | Introduces |\n|---|---|---|");
    let mut slices: Vec<&String> = rm.position.keys().collect();
    slices.sort_by_key(|id| rm.position[*id]);
    let mut local_items = Vec::new();
    for e in ledger.item.iter().chain(&ledger.extra) {
        if e.slice == LOCAL {
            local_items.push(e.key.as_str());
        }
    }
    for id in slices {
        let items: Vec<String> = ledger
            .item
            .iter()
            .chain(&ledger.extra)
            .filter(|e| &e.slice == id)
            .map(|e| {
                let mark = match e.status.as_str() {
                    "live" => "✅ ",
                    "store" => "🟡 ",
                    _ => "",
                };
                format!("{mark}{}", e.key)
            })
            .collect();
        let intro: Vec<String> = ix
            .slice
            .iter()
            .filter(|(_, (_, sl))| sl == id)
            .map(|(name, (kind, _))| format!("`{name}` ({kind})"))
            .collect();
        if items.is_empty() && intro.is_empty() {
            continue;
        }
        let _ = writeln!(
            s,
            "| {id} {} | {} | {} |",
            rm.title.get(id).map_or("", String::as_str),
            items.join(" · "),
            intro.join(" · ")
        );
    }
    if !local_items.is_empty() {
        let _ = writeln!(s, "| local (no server) | {} | |", local_items.join(" · "));
    }

    // Reuse: who depends on what.
    let _ = writeln!(s, "\n## Reuse: each contract and its consumers\n");
    let _ = writeln!(
        s,
        "Defined once in the catalog; every consumer below uses that one definition.\n"
    );
    let _ = writeln!(
        s,
        "| Contract | Kind | Slice | Used by |\n|---|---|---|---|"
    );
    let mut users: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in ledger.item.iter().chain(&ledger.extra) {
        for n in e
            .reads
            .iter()
            .chain(&e.sends)
            .chain(&e.queries)
            .chain(&e.endpoints)
        {
            users.entry(n.as_str()).or_default().push(e.key.as_str());
        }
    }
    let mut by_use: Vec<(&str, &Vec<&str>)> = users.iter().map(|(k, v)| (*k, v)).collect();
    by_use.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    for (name, who) in by_use {
        let (kind, sl) = ix
            .slice
            .get(name)
            .map_or(("?", "?"), |(k, s)| (*k, s.as_str()));
        let _ = writeln!(
            s,
            "| `{name}` | {kind} | {sl} | {} ({}) |",
            who.len(),
            who.join(" · ")
        );
    }

    // Mock reads.
    let reads = mock_reads();
    let total: usize = reads.values().sum();
    let _ = writeln!(s, "\n## Direct mock reads left: {total}\n");
    let _ = writeln!(s, "| File | `mock::` uses |\n|---|---|");
    for (file, n) in &reads {
        let _ = writeln!(s, "| `{file}` | {n} |");
    }
    s
}

#[test]
fn the_overview_in_the_repo_is_current() {
    let want = overview();
    let path = root().join(OVERVIEW);
    if updating() {
        std::fs::write(&path, &want).expect("writing the overview");
        return;
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        have == want,
        "{OVERVIEW} is out of date: run `UPDATE=1 just ledger`"
    );
}
