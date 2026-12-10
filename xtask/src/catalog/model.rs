//! What `check-catalog` reads: the catalog itself, the ROADMAP's slices and
//! delivery order, and the op names and HTTP paths the contract crates
//! spell.
//!
//! Unknown keys are refused (`deny_unknown_fields`), so a typo in the
//! catalog is an error, not a silently ignored field. Fields no rule reads
//! are still typed (prefixed `_`), so a wrong value type is an error too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

/// Slice id for things that never touch the server.
pub const LOCAL: &str = "local";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[serde(default)]
    pub context: Vec<Context>,
    #[serde(default)]
    pub store: Vec<Store>,
    #[serde(default)]
    pub entity: Vec<Entity>,
    #[serde(default)]
    pub derived: Vec<Derived>,
    #[serde(default)]
    pub command: Vec<Command>,
    #[serde(default)]
    pub event: Vec<Event>,
    #[serde(default)]
    pub query: Vec<Query>,
    #[serde(default)]
    pub endpoint: Vec<Endpoint>,
    #[serde(default)]
    pub local: Vec<Local>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub name: String,
    #[serde(rename = "owns")]
    _owns: String,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Store {
    pub name: String,
    #[serde(rename = "purpose")]
    _purpose: String,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    pub name: String,
    pub context: String,
    pub store: String,
    pub slice: String,
    #[serde(default, rename = "fields")]
    _fields: Vec<String>,
    #[serde(default)]
    pub protocol: bool,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Derived {
    pub name: String,
    pub store: String,
    pub inputs: Vec<String>,
    pub slice: String,
    #[serde(rename = "definition")]
    _definition: String,
    #[serde(default, rename = "protocol")]
    _protocol: bool,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    pub context: String,
    pub slice: String,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub emits: Vec<String>,
    #[serde(rename = "idempotent")]
    _idempotent: bool,
    /// An HTTP-only command: the path it is sent to (a contract const
    /// spells it), instead of a `Command.type` over the gateway.
    #[serde(default)]
    pub http: Option<String>,
    #[serde(default, rename = "protocol")]
    _protocol: bool,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub name: String,
    pub context: String,
    pub slice: String,
    pub updates: String,
    #[serde(default, rename = "protocol")]
    _protocol: bool,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub name: String,
    pub context: String,
    pub slice: String,
    pub returns: Vec<String>,
    #[serde(default, rename = "paging")]
    _paging: String,
    #[serde(default, rename = "protocol")]
    _protocol: bool,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub name: String,
    pub context: String,
    pub slice: String,
    #[serde(rename = "purpose")]
    _purpose: String,
    /// The path it is served at (a contract const spells it).
    #[serde(default)]
    pub http: Option<String>,
    #[serde(default, rename = "protocol")]
    _protocol: bool,
    #[serde(default, rename = "notes")]
    _notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Local {
    pub name: String,
    pub store: String,
    #[serde(rename = "purpose")]
    _purpose: String,
    #[serde(default, rename = "notes")]
    _notes: String,
}

/// The ROADMAP's slices: which exist, which are done, and in what order
/// they are delivered.
#[derive(Debug, Default)]
pub struct Roadmap {
    /// Slice id → done?
    pub done: BTreeMap<String, bool>,
    /// Slice id → position in the delivery order (0 = first).
    pub position: BTreeMap<String, usize>,
}

/// `cell` is `N.M` (digits on both sides of one dot).
fn slice_id(cell: &str) -> Option<&str> {
    let (a, b) = cell.split_once('.')?;
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    (digits(a) && digits(b)).then_some(cell)
}

impl Roadmap {
    /// Reads the slice table (`| status | id | title | … |`) and the
    /// "Delivery order" section. The order is: done slices first, then the
    /// milestones' "Slices, in order" chains, then the rest in table order.
    ///
    /// # Errors
    /// The "Delivery order" section is missing.
    pub fn parse(text: &str) -> Result<Self> {
        let mut done = BTreeMap::new();
        let mut table_order = Vec::new();
        for line in text.lines() {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            if cells.len() > 4
                && let Some(id) = slice_id(cells[2])
            {
                done.insert(id.to_owned(), cells[1].contains('✅'));
                table_order.push(id.to_owned());
            }
        }
        let mut order: Vec<String> = table_order
            .iter()
            .filter(|id| done.get(*id).copied().unwrap_or(false))
            .cloned()
            .collect();
        let delivery = text
            .split("## Delivery order")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .context("ROADMAP.md has no \"## Delivery order\" section")?;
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
            .into_iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        Ok(Self { done, position })
    }
}

/// How a contract crate documents an op name: `/// \`Command.type\`: …`
/// or `/// \`Event.type\`: …` at the start of the const's doc comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    Command,
    Event,
}

/// A `&str` const in a contract crate whose value is an op name (`ctx.op`)
/// or an HTTP path (`/v1/identity/me`).
#[derive(Debug, Clone)]
pub struct Named {
    /// `file:line`, for the report.
    pub at: String,
    /// The contract crate, as Rust spells it (`kizuna_contract_identity`).
    pub krate: String,
    /// The const's name (`FETCH_PROFILES`).
    pub ident: String,
    pub value: String,
    /// What its doc comment says it is, if it says.
    pub wire: Option<Wire>,
}

impl Named {
    /// An op name (`ctx.op`), not an HTTP path.
    #[must_use]
    pub fn is_op(&self) -> bool {
        is_op_name(&self.value)
    }
}

/// The op-name and HTTP-path string consts in one Rust source of crate
/// `krate` (`#[cfg(test)]` code and everything after it is skipped).
#[must_use]
pub fn named_in(file: &str, krate: &str, source: &str) -> Vec<Named> {
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    let mut doc_head: Option<&str> = None;
    for (i, line) in lines.iter().enumerate() {
        let code = line.trim();
        if code.starts_with("#[cfg(test)]") {
            break;
        }
        if let Some(doc) = code.strip_prefix("///") {
            doc_head.get_or_insert(doc);
            continue;
        }
        if code.starts_with("#[") {
            continue;
        }
        let head = doc_head.take();
        let Some((decl, rest)) = code.split_once(": &str =") else {
            continue;
        };
        let Some((_, ident)) = decl.split_once("const ") else {
            continue;
        };
        // rustfmt moves a long value to the next line.
        let rest = if rest.contains('"') {
            rest
        } else {
            lines.get(i + 1).copied().unwrap_or_default()
        };
        let Some(value) = rest.split('"').nth(1) else {
            continue;
        };
        if !is_op_name(value) && !is_http_path(value) {
            continue;
        }
        let wire = head.and_then(|h| {
            if h.contains("`Command.type`") {
                Some(Wire::Command)
            } else if h.contains("`Event.type`") {
                Some(Wire::Event)
            } else {
                None
            }
        });
        found.push(Named {
            at: format!("{file}:{}", i + 1),
            krate: krate.to_owned(),
            ident: ident.trim().to_owned(),
            value: value.to_owned(),
            wire,
        });
    }
    found
}

/// `lower_snake.lower_snake`.
fn is_op_name(value: &str) -> bool {
    let snake = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    value
        .split_once('.')
        .is_some_and(|(a, b)| snake(a) && snake(b))
}

/// `/` and then path characters (`/v1/media/files/{id}`): no spaces, no
/// query.
#[must_use]
pub fn is_http_path(value: &str) -> bool {
    value.len() > 1
        && value.starts_with('/')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | '{' | '}'))
}

/// Every op-name and HTTP-path const in `contracts/*/src`, test files left
/// out.
///
/// # Errors
/// A directory or file can't be read, or a contract's manifest has no
/// package name.
pub fn contract_names(root: &Path) -> Result<Vec<Named>> {
    let mut files = Vec::new();
    let contracts = root.join("contracts");
    for entry in std::fs::read_dir(&contracts).context("reading contracts/")? {
        let dir = entry?.path();
        let src = dir.join("src");
        if src.is_dir() {
            let krate = package_name(&dir)?.replace('-', "_");
            let mut own = Vec::new();
            rust_files(&src, &mut own)?;
            files.extend(own.into_iter().map(|f| (f, krate.clone())));
        }
    }
    files.sort();
    let mut names = Vec::new();
    for (path, krate) in files {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        let shown = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let text = std::fs::read_to_string(&path).with_context(|| format!("reading {shown}"))?;
        names.extend(named_in(&shown, &krate, &text));
    }
    if names.is_empty() {
        bail!("no op names found under contracts/*/src");
    }
    Ok(names)
}

/// `[package] name` of the crate in `dir`.
fn package_name(dir: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct Manifest {
        package: Package,
    }
    #[derive(Deserialize)]
    struct Package {
        name: String,
    }
    let path = dir.join("Cargo.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let manifest: Manifest =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(manifest.package.name)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests") {
                rust_files(&path, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}
