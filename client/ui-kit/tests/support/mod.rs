//! Reading `docs/design` from the kit's tests.

#![allow(dead_code, clippy::cast_possible_truncation)]

use std::path::PathBuf;

use serde_json::Value;

/// `docs/design/<name>`.
pub fn design_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design")
        .join(name)
}

/// `docs/design/design-tokens.json`.
pub fn design() -> Value {
    let path = design_path("design-tokens.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("the design tokens are JSON")
}

pub fn arr(value: &Value) -> &Vec<Value> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("expected a list, found {value}"))
}

pub fn str_of(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("expected a string, found {value}"))
}

pub fn num(value: &Value) -> f32 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("expected a number, found {value}")) as f32
}

/// The item of `list` whose `name` is `name`.
pub fn named<'a>(list: &'a Value, name: &str) -> &'a Value {
    arr(list)
        .iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("no token {name}"))
}

/// `#rrggbb` or `#rrggbbaa` as `0xRRGGBBAA`.
pub fn hex(value: &Value) -> u32 {
    let text = str_of(value).trim_start_matches('#');
    let rgba = match text.len() {
        6 => format!("{text}ff"),
        8 => text.to_owned(),
        _ => panic!("not a colour: {value}"),
    };
    u32::from_str_radix(&rgba, 16).unwrap_or_else(|_| panic!("not a colour: {value}"))
}
