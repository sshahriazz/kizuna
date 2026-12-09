//! The portable lint check over small manifests.

use super::*;

const WORKSPACE: &str = r#"
    [rust]
    unsafe_code = "forbid"
    [clippy]
    all = { level = "warn", priority = -1 }
    print_stdout = "allow"
    unwrap_used = "warn"
"#;

const GOOD: &str = r#"
    [rust]
    unsafe_code = "forbid"
    [clippy]
    all = { level = "warn", priority = -1 }
    print_stdout = "allow"
    unwrap_used = "forbid"
    expect_used = "forbid"
    indexing_slicing = "forbid"
    panic = "forbid"
    missing_docs_in_private_items = "deny"
    module_name_repetitions = { level = "allow", priority = -1 }
"#;

fn found(lints: &str) -> Vec<String> {
    let workspace: Table = WORKSPACE.parse().unwrap();
    let lints: Table = lints.parse().unwrap();
    problems("core", &workspace, Some(&lints))
}

fn found_without(line: &str) -> Vec<String> {
    found(&GOOD.replace(line, ""))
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
    // unsafe_code, all and print_stdout, then the strict four.
    assert_eq!(found.len(), 7, "{found:?}");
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

/// Bypass (a): at `deny`, a source `#[allow]` or `#[expect]` would lower a
/// strict lint; only `forbid` makes rustc refuse that.
#[test]
fn a_strict_lint_below_forbid_is_found() {
    for (from, to) in [
        ("expect_used = \"forbid\"", "expect_used = \"deny\""),
        ("expect_used = \"forbid\"", "expect_used = \"warn\""),
        (
            "panic = \"forbid\"",
            "panic = { level = \"deny\", priority = 1 }",
        ),
    ] {
        let found = found(&GOOD.replace(from, to));
        assert_eq!(found.len(), 1, "{to}: {found:?}");
        assert!(found[0].contains("must be \"forbid\""), "{found:?}");
    }
    let found = found_without("indexing_slicing = \"forbid\"");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("indexing_slicing must be \"forbid\" (it is missing)"));
}

/// Bypass (b): a group or lint at a priority at or above the strict four's
/// is applied after them.
#[test]
fn a_local_entry_turning_the_strict_lints_down_is_found() {
    let with = |extra: &str| found(&format!("{GOOD}\n{extra}\n"));
    for lowered in [
        "restriction = { level = \"allow\", priority = 1 }",
        "restriction = { level = \"allow\", priority = -5 }",
        "restriction = \"warn\"",
    ] {
        let found = with(lowered);
        assert_eq!(found.len(), 1, "{lowered}: {found:?}");
        assert!(
            found[0].contains("restriction must not be lowered"),
            "{found:?}"
        );
    }
    assert_eq!(
        with("restriction = { level = \"deny\", priority = -1 }"),
        Vec::<String>::new()
    );
    for extra in [
        "option_unwrap_used = \"allow\"",
        "too_many_lines = { level = \"warn\", priority = 3 }",
    ] {
        let found = with(extra);
        assert_eq!(found.len(), 1, "{extra}: {found:?}");
        assert!(found[0].contains("needs a priority below"), "{found:?}");
    }
    // Below the strict four is fine, and the workspace's own entries count
    // as the workspace's.
    assert_eq!(
        with("option_unwrap_used = { level = \"allow\", priority = -1 }"),
        Vec::<String>::new()
    );
}
