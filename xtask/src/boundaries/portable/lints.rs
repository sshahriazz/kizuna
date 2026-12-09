//! Portable crates' strict lints (ADR 038, docs/CLIENT-WORK.md C0.6): no
//! `unwrap`, `expect`, unchecked indexing or `panic!` outside tests. That
//! removes the common panics, not all of them: `Vec::remove`/`insert` out
//! of range, `% 0` and `len() - 1` underflow are not covered (clippy's
//! `arithmetic_side_effects` is a possible later step). A panic in wasm
//! aborts the page's module, and over FFI it must be caught.
//!
//! Cargo refuses local lints beside `[lints] workspace = true`, so a
//! portable crate spells its `[lints]` out: the workspace's, plus the four.
//! This check keeps that honest:
//! - every `[workspace.lints]` entry appears in the crate unchanged (the
//!   four excepted), so a lint added to the workspace cannot skip them;
//! - the four are `forbid`, so no `#[allow]` or `#[expect]` in the source
//!   can lower them (rustc refuses it); tests may still break them through
//!   clippy.toml's `allow-*-in-tests`, which the lints themselves honour;
//! - no other clippy entry turns them down: `restriction` (their group)
//!   only at `deny` or `forbid`, and a crate's own `allow` or `warn` entries
//!   sit at a lower priority than the four, so they apply first.

use toml::{Table, Value};

/// The lints every portable crate forbids (clippy's).
pub const STRICT: [&str; 4] = ["unwrap_used", "expect_used", "indexing_slicing", "panic"];

const WHY: &str = "portable crates forbid unwrap, expect, unchecked indexing and panic \
                   outside tests (ADR 038, C0.6)";

/// An entry's level and priority (`"warn"` or `{ level, priority }`).
fn level(value: &Value) -> (Option<&str>, i64) {
    match value {
        Value::String(s) => (Some(s.as_str()), 0),
        Value::Table(t) => (
            t.get("level").and_then(Value::as_str),
            t.get("priority").and_then(Value::as_integer).unwrap_or(0),
        ),
        _ => (None, 0),
    }
}

/// What is wrong with `crate_name`'s `[lints]` (`lints`, absent when the
/// manifest has none) against `[workspace.lints]` (`workspace`).
pub fn problems(crate_name: &str, workspace: &Table, lints: Option<&Table>) -> Vec<String> {
    let empty = Table::new();
    let lints = lints.unwrap_or(&empty);
    if lints.get("workspace").and_then(Value::as_bool) == Some(true) {
        return vec![format!(
            "{crate_name}: `[lints] workspace = true` cannot add the strict lints; spell \
             out [lints.rust] and [lints.clippy] (the workspace's, plus {}): {WHY}",
            STRICT.join(", ")
        )];
    }
    let mut problems = Vec::new();
    copied(crate_name, workspace, lints, &mut problems);
    let clippy = lints.get("clippy").and_then(Value::as_table);
    let mut strict_priority = i64::MAX;
    for lint in STRICT {
        let (lvl, priority) = clippy.and_then(|t| t.get(lint)).map_or((None, 0), level);
        strict_priority = strict_priority.min(priority);
        if lvl != Some("forbid") {
            problems.push(format!(
                "{crate_name}: [lints.clippy] {lint} must be \"forbid\" (it is {}): {WHY}",
                lvl.unwrap_or("missing")
            ));
        }
    }
    let shared = workspace.get("clippy").and_then(Value::as_table);
    for (lint, value) in clippy.into_iter().flatten() {
        if STRICT.contains(&lint.as_str()) {
            continue;
        }
        let (lvl, priority) = level(value);
        let lowers = matches!(lvl, Some("allow" | "warn"));
        if lint == "restriction" && !matches!(lvl, Some("deny" | "forbid")) {
            problems.push(format!(
                "{crate_name}: [lints.clippy] restriction must not be lowered (it holds the \
                 strict lints): {WHY}"
            ));
        } else if lowers
            && priority >= strict_priority
            && shared.and_then(|t| t.get(lint)) != Some(value)
        {
            problems.push(format!(
                "{crate_name}: [lints.clippy] {lint} = {} needs a priority below the strict \
                 lints' ({strict_priority}), e.g. {{ level = \"{}\", priority = {} }}: {WHY}",
                show(value),
                lvl.unwrap_or_default(),
                strict_priority.saturating_sub(1)
            ));
        }
    }
    problems
}

/// Every `[workspace.lints]` entry, but the strict four, copied unchanged.
fn copied(crate_name: &str, workspace: &Table, lints: &Table, problems: &mut Vec<String>) {
    for (tool, entries) in workspace {
        let Some(entries) = entries.as_table() else {
            continue;
        };
        let local = lints.get(tool).and_then(Value::as_table);
        for (lint, level) in entries {
            if tool == "clippy" && STRICT.contains(&lint.as_str()) {
                continue;
            }
            let have = local.and_then(|t| t.get(lint));
            if have != Some(level) {
                problems.push(format!(
                    "{crate_name}: [lints.{tool}] {lint} must be {} as in \
                     [workspace.lints.{tool}] (it is {}): portable crates copy the \
                     workspace's lints",
                    show(level),
                    have.map_or_else(|| "missing".to_owned(), show)
                ));
            }
        }
    }
}

/// A lint level as written in a manifest: `"warn"`, `{ level = "warn", priority = -1 }`.
fn show(value: &Value) -> String {
    match value {
        Value::String(s) => format!("\"{s}\""),
        Value::Integer(i) => i.to_string(),
        Value::Table(t) => {
            let entries: Vec<String> = t
                .iter()
                .map(|(k, v)| format!("{k} = {}", show(v)))
                .collect();
            format!("{{ {} }}", entries.join(", "))
        }
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests;
