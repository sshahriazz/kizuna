//! Portable crates' strict lints (ADR 038, docs/CLIENT-WORK.md C0.6): no
//! `unwrap`, `expect`, unchecked indexing or `panic!` outside tests, so the
//! engine stays panic-free on every host (a panic in wasm aborts the page's
//! module; over FFI it is undefined behaviour unless caught).
//!
//! Cargo refuses local lints beside `[lints] workspace = true`, so a
//! portable crate spells its `[lints]` out: the workspace's, plus the four
//! at `deny`. This check keeps the copy honest: every `[workspace.lints]`
//! entry must appear in the crate unchanged (the four excepted, which must
//! be `deny` or `forbid`), so a lint added to the workspace cannot silently
//! skip the portable crates. Extra local lints are fine.

use toml::{Table, Value};

/// The lints every portable crate denies (clippy's). Tests may break them:
/// clippy.toml's `allow-*-in-tests`.
pub const STRICT: [&str; 4] = ["unwrap_used", "expect_used", "indexing_slicing", "panic"];

/// What is wrong with `crate_name`'s `[lints]` (`lints`, absent when the
/// manifest has none) against `[workspace.lints]` (`workspace`).
pub fn problems(crate_name: &str, workspace: &Table, lints: Option<&Table>) -> Vec<String> {
    let empty = Table::new();
    let lints = lints.unwrap_or(&empty);
    let why = "portable crates deny unwrap, expect, unchecked indexing and panic \
               outside tests (ADR 038, C0.6)";
    if lints.get("workspace").and_then(Value::as_bool) == Some(true) {
        return vec![format!(
            "{crate_name}: `[lints] workspace = true` cannot add the strict lints; spell \
             out [lints.rust] and [lints.clippy] (the workspace's, plus {}): {why}",
            STRICT.join(", ")
        )];
    }
    let mut problems = Vec::new();
    for (tool, entries) in workspace {
        let Some(entries) = entries.as_table() else {
            continue;
        };
        let local = lints.get(tool).and_then(Value::as_table);
        for (lint, level) in entries {
            if tool == "clippy" && STRICT.contains(&lint.as_str()) {
                continue; // checked below, with the ones the workspace lacks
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
    let clippy = lints.get("clippy").and_then(Value::as_table);
    for lint in STRICT {
        let level = clippy.and_then(|t| t.get(lint)).and_then(|v| match v {
            Value::String(s) => Some(s.as_str()),
            Value::Table(t) => t.get("level").and_then(Value::as_str),
            _ => None,
        });
        if !matches!(level, Some("deny" | "forbid")) {
            problems.push(format!(
                "{crate_name}: [lints.clippy] {lint} must be \"deny\" (it is {}): {why}",
                level.unwrap_or("missing")
            ));
        }
    }
    problems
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
mod tests {
    use super::*;

    const WORKSPACE: &str = r#"
        [rust]
        unsafe_code = "forbid"
        [clippy]
        all = { level = "warn", priority = -1 }
        unwrap_used = "warn"
    "#;

    const GOOD: &str = r#"
        [rust]
        unsafe_code = "forbid"
        [clippy]
        all = { level = "warn", priority = -1 }
        unwrap_used = "deny"
        expect_used = "deny"
        indexing_slicing = "deny"
        panic = { level = "forbid", priority = 1 }
        missing_docs_in_private_items = "warn"
    "#;

    fn found(lints: &str) -> Vec<String> {
        let workspace: Table = WORKSPACE.parse().unwrap();
        let lints: Table = lints.parse().unwrap();
        problems("core", &workspace, Some(&lints))
    }

    #[test]
    fn the_workspace_lints_plus_the_strict_four_pass() {
        assert_eq!(found(GOOD), Vec::<String>::new());
    }

    #[test]
    fn workspace_true_is_refused() {
        let found = found("workspace = true");
        assert_eq!(found.len(), 1);
        assert!(
            found[0].contains("cannot add the strict lints"),
            "{found:?}"
        );
    }

    #[test]
    fn no_lints_at_all_names_every_missing_one() {
        let workspace: Table = WORKSPACE.parse().unwrap();
        let found = problems("core", &workspace, None);
        // unsafe_code and all, then the strict four.
        assert_eq!(found.len(), 6, "{found:?}");
    }

    #[test]
    fn a_dropped_or_changed_workspace_lint_is_found() {
        let found = found(&GOOD.replace("unsafe_code = \"forbid\"", "unsafe_code = \"warn\""));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("[lints.rust] unsafe_code must be \"forbid\"")
                && found[0].contains("(it is \"warn\")"),
            "{found:?}"
        );
        let found = found_without("all = { level = \"warn\", priority = -1 }");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("all must be { level = \"warn\", priority = -1 }")
                && found[0].contains("(it is missing)"),
            "{found:?}"
        );
    }

    #[test]
    fn a_strict_lint_below_deny_is_found() {
        let found = found(&GOOD.replace("expect_used = \"deny\"", "expect_used = \"warn\""));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("expect_used must be \"deny\" (it is warn)"));
        let found = found_without("indexing_slicing = \"deny\"");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("indexing_slicing must be \"deny\" (it is missing)"));
    }

    fn found_without(line: &str) -> Vec<String> {
        found(&GOOD.replace(line, ""))
    }
}
