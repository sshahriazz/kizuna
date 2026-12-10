//! Which catalog entries the client has a path for, and which derived
//! values and local state something reads.
//!
//! **A client path,** by kind:
//!
//! - **command, query, event:** a shipped client file names the contract
//!   const that spells the entry's name (or a contract function built on
//!   it), and names that const's crate (`use kizuna_contract_identity::…`),
//!   so two crates' consts of one name are never confused;
//! - **HTTP-only command, endpoint:** the same, for the const that spells
//!   its `http` path; an endpoint with no `http` path has nothing to follow;
//! - **entity, derived value, local state:** a shipped client item's doc
//!   comment tags it (``the catalog's `X` ``, [`super::mentions`]).
//!
//! **Read:** a derived value or local state is read when another derived
//! value takes it as an input, or the client has a path for it.
//!
//! A tag naming nothing in the catalog is a problem (a renamed entry left
//! its tag behind); ``the catalog's `Entity.field` `` names a field of an
//! entity and is fine.

use std::collections::BTreeSet;

use super::mentions::{ContractFn, Mentions};
use crate::catalog::model::{Catalog, LOCAL, Named};

/// A shipped client file and what it names.
#[derive(Debug)]
pub struct ClientFile {
    pub path: String,
    pub mentions: Mentions,
}

/// A catalog entry's kind, in the catalog's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Entity,
    Derived,
    Command,
    Event,
    Query,
    Endpoint,
    Local,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Entity,
        Self::Derived,
        Self::Command,
        Self::Event,
        Self::Query,
        Self::Endpoint,
        Self::Local,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Entity => "entity",
            Self::Derived => "derived",
            Self::Command => "command",
            Self::Event => "event",
            Self::Query => "query",
            Self::Endpoint => "endpoint",
            Self::Local => "local",
        }
    }
}

/// One catalog entry's coverage.
#[derive(Debug)]
pub struct Entry<'a> {
    pub kind: Kind,
    pub name: &'a str,
    /// Its introducing slice (`local` for local state).
    pub slice: &'a str,
    /// The client file that is its path, if any.
    pub client: Option<String>,
    /// Another catalog entry reads it (a derived value's input).
    pub read_in_catalog: bool,
    /// An endpoint with no `http` path: no client path to follow.
    pub no_path: bool,
}

impl Entry<'_> {
    /// Read by something: the client, or another catalog entry.
    #[must_use]
    pub fn read(&self) -> bool {
        self.client.is_some() || self.read_in_catalog
    }
}

/// Every entry's coverage, in catalog order, and the problems (tags naming
/// nothing in the catalog).
#[must_use]
pub fn coverage<'a>(
    c: &'a Catalog,
    names: &[Named],
    fns: &[ContractFn],
    files: &[ClientFile],
) -> (Vec<Entry<'a>>, Vec<String>) {
    let inputs: BTreeSet<&str> = c
        .derived
        .iter()
        .flat_map(|d| &d.inputs)
        .map(String::as_str)
        .collect();
    let wire = |value: &str| spelled_by(value, names, fns, files);
    let tagged = |name: &str| {
        files
            .iter()
            .find(|f| f.mentions.tags.iter().any(|t| t == name))
            .map(|f| f.path.clone())
    };
    let entry = |kind, name: &'a String, slice: &'a str, client| Entry {
        kind,
        name,
        slice,
        client,
        read_in_catalog: inputs.contains(name.as_str()),
        no_path: false,
    };
    let mut out = Vec::new();
    for x in &c.entity {
        out.push(entry(Kind::Entity, &x.name, &x.slice, tagged(&x.name)));
    }
    for x in &c.derived {
        out.push(entry(Kind::Derived, &x.name, &x.slice, tagged(&x.name)));
    }
    for x in &c.command {
        let value = x.http.as_deref().unwrap_or(&x.name);
        out.push(entry(Kind::Command, &x.name, &x.slice, wire(value)));
    }
    for x in &c.event {
        out.push(entry(Kind::Event, &x.name, &x.slice, wire(&x.name)));
    }
    for x in &c.query {
        out.push(entry(Kind::Query, &x.name, &x.slice, wire(&x.name)));
    }
    for x in &c.endpoint {
        let client = x.http.as_deref().and_then(wire);
        out.push(Entry {
            no_path: x.http.is_none(),
            ..entry(Kind::Endpoint, &x.name, &x.slice, client)
        });
    }
    for x in &c.local {
        out.push(entry(Kind::Local, &x.name, LOCAL, tagged(&x.name)));
    }
    (out, unknown_tags(c, files))
}

/// The first client file that names a contract const spelling `value` (or
/// a contract function of its crate built on it), and its crate.
fn spelled_by(
    value: &str,
    names: &[Named],
    fns: &[ContractFn],
    files: &[ClientFile],
) -> Option<String> {
    names.iter().filter(|n| n.value == value).find_map(|n| {
        let carriers: Vec<&str> = fns
            .iter()
            .filter(|f| f.krate == n.krate && f.names.contains(&n.ident))
            .map(|f| f.name.as_str())
            .collect();
        files
            .iter()
            .find(|f| {
                let ids = &f.mentions.idents;
                ids.contains(&n.krate)
                    && (ids.contains(&n.ident) || carriers.iter().any(|c| ids.contains(*c)))
            })
            .map(|f| f.path.clone())
    })
}

/// Tags that name nothing in the catalog (`Entity.field` is fine).
fn unknown_tags(c: &Catalog, files: &[ClientFile]) -> Vec<String> {
    let entities: BTreeSet<&str> = c.entity.iter().map(|x| x.name.as_str()).collect();
    let known: BTreeSet<&str> = entities
        .iter()
        .copied()
        .chain(c.derived.iter().map(|x| x.name.as_str()))
        .chain(c.command.iter().map(|x| x.name.as_str()))
        .chain(c.event.iter().map(|x| x.name.as_str()))
        .chain(c.query.iter().map(|x| x.name.as_str()))
        .chain(c.endpoint.iter().map(|x| x.name.as_str()))
        .chain(c.local.iter().map(|x| x.name.as_str()))
        .collect();
    let mut problems = Vec::new();
    for f in files {
        for tag in &f.mentions.tags {
            let field_of_entity = tag
                .split_once('.')
                .is_some_and(|(e, field)| entities.contains(e) && !field.is_empty());
            if !known.contains(tag.as_str()) && !field_of_entity {
                problems.push(format!(
                    "{}: a doc comment names the catalog's `{tag}`, which the catalog doesn't define",
                    f.path
                ));
            }
        }
    }
    problems
}
