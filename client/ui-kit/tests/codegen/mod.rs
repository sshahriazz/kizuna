//! The token generator: `docs/design/design-tokens.json` v2 → `src/tokens/generated/*.rs`.
//!
//! It writes plain Rust data into the types of `src/tokens/types.rs`; `rustfmt` formats the
//! output so the committed files pass `cargo fmt --check` as they are. Names come from the
//! JSON too, so a token added or renamed there changes the generated structs, and code that
//! used an old name stops compiling.

mod budget;
mod coverage;
mod icons;
mod identity;
mod motion;
mod scales;
mod sets;
mod text;
mod variants;

use serde_json::Value;

pub use text::rustfmt;

/// Every generated file: `(path under src/tokens/generated, source before rustfmt)`.
#[must_use]
pub fn generate(json: &Value) -> Vec<(String, String)> {
    coverage::check(json);
    let ids = identity_ids(json);
    let mut files = vec![
        ("mod.rs".to_owned(), module(&ids)),
        ("identity.rs".to_owned(), identity::enum_file(json, &ids)),
        ("colors.rs".to_owned(), sets::colors_file(json)),
        ("icons.rs".to_owned(), icons::icons_file(json)),
        ("variants.rs".to_owned(), variants::variants_file(json)),
    ];
    for (name, source) in sets::sets_files(json)
        .into_iter()
        .chain(scales::scales_files(json))
        .chain([
            ("motion_values.rs", motion::motion_file(json)),
            ("budget.rs", budget::budget_file(json)),
        ])
    {
        files.push((name.to_owned(), source));
    }
    for id in &ids {
        files.push((format!("{id}.rs"), identity::data_file(json, id)));
    }
    files
}

/// The identities in the order people are offered them (`preferences.identity.choices`).
fn identity_ids(json: &Value) -> Vec<String> {
    let ids: Vec<String> = arr(&json["preferences"]["identity"]["choices"])
        .iter()
        .map(|id| str_of(id).to_owned())
        .collect();
    for id in &ids {
        let status = str_of(&json["identities"][id]["status"]);
        assert_eq!(
            status, "complete",
            "identity {id} is a slot ({status}); K1 needs all filled"
        );
    }
    ids
}

/// The generated modules besides the identities' data, each re-exported.
const MODULES: [&str; 11] = [
    "budget",
    "colors",
    "density",
    "icons",
    "identity",
    "motion_sets",
    "motion_values",
    "shape_sets",
    "sizes",
    "type_set",
    "variants",
];

fn module(ids: &[String]) -> String {
    let mut out = text::header();
    for name in MODULES
        .iter()
        .map(|m| (*m).to_owned())
        .chain(ids.iter().cloned())
    {
        out.push_str(&format!("mod {name};\n"));
    }
    out.push('\n');
    for name in MODULES {
        out.push_str(&format!("pub use {name}::*;\n"));
    }
    out
}

// ------------------------------------------------------------ JSON access (panics are reports)

fn arr(value: &Value) -> &Vec<Value> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("expected an array, found {value}"))
}

fn str_of(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("expected a string, found {value}"))
}

fn num(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("expected a number, found {value}"))
}

/// An object's keys, sorted (the JSON crate may or may not keep the file's order).
fn keys(value: &Value) -> Vec<&String> {
    let mut keys: Vec<&String> = value
        .as_object()
        .unwrap_or_else(|| panic!("expected an object, found {value}"))
        .keys()
        .collect();
    keys.sort();
    keys
}

/// The entry of `list` whose `name` is `name`.
fn named<'a>(list: &'a Value, name: &str) -> &'a Value {
    arr(list)
        .iter()
        .find(|entry| entry["name"] == name)
        .unwrap_or_else(|| panic!("no token named {name}"))
}

/// The names of a token list, in order.
fn names(list: &Value) -> Vec<String> {
    arr(list)
        .iter()
        .map(|t| str_of(&t["name"]).to_owned())
        .collect()
}
