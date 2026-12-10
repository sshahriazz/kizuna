//! Rule 6: what a done slice ships is spelled by a contract const.
//!
//! - every `http` path (an HTTP-only command's, an endpoint's) is the value
//!   of a contract const, so the server and the client name the same path;
//! - an HTTP-only command has no `Command.type` const: once a contract
//!   spells its name, it travels over the gateway and the marker is stale;
//! - every command, query and event of a slice the ROADMAP marks done is
//!   spelled by a contract const, unless it is an HTTP-only command.
//!
//! Endpoints need no `http` path (the sign-in callback is served by the
//! app itself, on its own path), and slices not done yet are planned work:
//! `just ledger` lists what they lack.

use std::collections::BTreeSet;

use super::model::{Catalog, Named, Roadmap, is_http_path};

/// Rule 6's problems.
#[must_use]
pub fn contract_consts(c: &Catalog, rm: &Roadmap, names: &[Named]) -> Vec<String> {
    let ops: BTreeSet<&str> = names
        .iter()
        .filter(|n| n.is_op())
        .map(|n| n.value.as_str())
        .collect();
    let paths: BTreeSet<&str> = names
        .iter()
        .filter(|n| !n.is_op())
        .map(|n| n.value.as_str())
        .collect();
    let mut problems = Vec::new();
    let mut path_spelled = |who: String, path: &str| {
        if !is_http_path(path) {
            problems.push(format!(
                "{who}: http = {path:?} is not a path (`/` and path characters)"
            ));
        } else if !paths.contains(path) {
            problems.push(format!(
                "{who}: no contract const spells its http path {path}"
            ));
        }
    };
    for x in &c.command {
        if let Some(path) = &x.http {
            path_spelled(format!("command {}", x.name), path);
        }
    }
    for x in &c.endpoint {
        if let Some(path) = &x.http {
            path_spelled(format!("endpoint {}", x.name), path);
        }
    }
    for x in c.command.iter().filter(|x| x.http.is_some()) {
        if ops.contains(x.name.as_str()) {
            problems.push(format!(
                "command {}: marked HTTP-only (http = …), but a contract const spells it: \
                 it travels over the gateway now, so drop the marker",
                x.name
            ));
        }
    }
    let done = |slice: &str| rm.done.get(slice).copied().unwrap_or(false);
    let wire = c
        .command
        .iter()
        .filter(|x| x.http.is_none())
        .map(|x| ("command", &x.name, &x.slice))
        .chain(c.query.iter().map(|x| ("query", &x.name, &x.slice)))
        .chain(c.event.iter().map(|x| ("event", &x.name, &x.slice)));
    for (kind, name, slice) in wire {
        if done(slice) && !ops.contains(name.as_str()) {
            problems.push(format!(
                "{kind} {name}: slice {slice} is done, but no contract const spells it \
                 (an HTTP-only command says so with http = \"/its/path\")"
            ));
        }
    }
    problems
}
