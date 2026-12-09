//! Reading `docs/design` from the kit's tests.

#![allow(dead_code, clippy::cast_possible_truncation)]

use std::path::PathBuf;
use std::time::Duration;

use gpui::{Pixels, px};
use kizuna_ui_kit::Theme;
use kizuna_ui_kit::tokens::{Density, Identity, Variant};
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

/// The item of `list` whose `key` is `id`.
pub fn named_by<'a>(list: &'a Value, key: &str, id: &str) -> &'a Value {
    arr(list)
        .iter()
        .find(|item| item[key] == id)
        .unwrap_or_else(|| panic!("no {key} {id}"))
}

/// Calls `check` with every theme the kit can show (3 identities × 4 themes × 2 densities),
/// built through `Theme::new`, with its identity's JSON block and its theme id.
pub fn each_theme(mut check: impl FnMut(&Value, &str, Density, &Theme)) {
    let json = design();
    let themes = arr(&json["themes"]);
    assert_eq!(themes.len(), Variant::ALL.len());
    for identity in Identity::ALL {
        let block = &json["identities"][identity.id()];
        assert!(block.is_object(), "{identity:?} is in the JSON");
        for (variant, theme) in Variant::ALL.into_iter().zip(themes) {
            assert_eq!(str_of(&theme["id"]), variant.id());
            for density in Density::ALL {
                let built = Theme::new(identity, variant, density, 1.0);
                assert_eq!(built.variant(), variant);
                assert_eq!(built.density(), density);
                check(block, variant.id(), density, &built);
            }
        }
    }
}

/// `matsuri light comfortable`, for messages.
pub fn label(block: &Value, theme: &str, density: Density) -> String {
    format!("{} {theme} {}", str_of(&block["meta"]["id"]), density.id())
}

/// Milliseconds as a duration.
pub fn ms(value: &Value) -> Duration {
    Duration::from_millis(value.as_u64().unwrap_or_else(|| panic!("ms: {value}")))
}

/// Pixels from a JSON number.
pub fn pixels(value: &Value) -> Pixels {
    px(num(value))
}
