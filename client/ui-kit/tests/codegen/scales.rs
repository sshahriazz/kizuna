//! Space, sizes and layout: the fixed values and the density ones.

use serde_json::Value;

use super::text::{doc, field, float, header, pascal, px, snake};
use super::{arr, keys, named, num, str_of};

/// `density.rs` (the density set and space) and `sizes.rs` (sizes and layout).
pub fn scales_files(json: &Value) -> [(&'static str, String); 2] {
    let shared = &json["shared"];
    let mut density = header();
    density.push_str("use gpui::{Pixels, px};\n\n");
    let parted = density_set(&mut density, json);
    let space = scale(&shared["space"]["tokens"], "space-", "s", &parted);
    let size = scale(&shared["size"]["tokens"], "size-", "s", &parted);
    let layout = scale(&shared["layout"]["tokens"], "layout-", "l", &parted);
    fixed_parts(&mut density, &shared["space"]["tokens"]);
    emit_scale(
        &mut density,
        "Space",
        "Space (docs/04 §4, Grid and space).",
        &space,
        &[],
    );
    lengths(
        &mut density,
        json,
        "Space",
        &shared["space"]["tokens"],
        "space-",
        "s",
    );
    let mut sizes = header();
    sizes.push_str("use gpui::{Pixels, px};\n\nuse crate::tokens::{DensitySet, PresenceSize};\n\n");
    fixed_parts(&mut sizes, &shared["size"]["tokens"]);
    fixed_parts(&mut sizes, &shared["layout"]["tokens"]);
    emit_scale(
        &mut sizes,
        "Sizes",
        "Every fixed size (docs/04 §4, Sizes).",
        &size,
        &sizes_extra(shared),
    );
    lengths(
        &mut sizes,
        json,
        "Sizes",
        &shared["size"]["tokens"],
        "size-",
        "s",
    );
    emit_scale(
        &mut sizes,
        "Layout",
        "Regions, limits and breakpoints (docs/04 §5).",
        &layout,
        &layout_extra(shared),
    );
    lengths(
        &mut sizes,
        json,
        "Layout",
        &shared["layout"]["tokens"],
        "layout-",
        "l",
    );
    [("density.rs", density), ("sizes.rs", sizes)]
}

/// `(field, type, value expression, doc)`.
type Entry = (String, String, String, String);

/// Declares the density set; returns the density tokens that have named parts.
fn density_set(out: &mut String, json: &Value) -> Vec<String> {
    let first = str_of(&json["preferences"]["identity"]["choices"][0]);
    let values = &json["identities"][first]["density"]["tokens"];
    out.push_str(&doc(
        "The values that change with density; each identity gives both sets (docs/04 §6).",
    ));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq)]\npub struct DensitySet {\n");
    for name in arr(&json["shared"]["density"]["tokens"]) {
        let name = str_of(name);
        let token = named(values, name);
        out.push_str(&doc(str_of(&token["usage"])));
        let ty = if token["comfortable"].is_object() {
            pascal(name)
        } else {
            "Pixels".to_owned()
        };
        out.push_str(&format!("pub {}: {ty},\n", snake(name)));
    }
    out.push_str("}\n\n");
    let mut parted = Vec::new();
    for name in arr(&json["shared"]["density"]["tokens"]) {
        let token = named(values, str_of(name));
        if token["comfortable"].is_object() {
            part_struct(
                out,
                str_of(name),
                &token["comfortable"],
                str_of(&token["usage"]),
            );
            parted.push(str_of(name).to_owned());
        }
    }
    parted
}

/// `length(name)`: every plain length of a scale by its token name, for tools and tests.
fn lengths(
    out: &mut String,
    json: &Value,
    ty: &str,
    list: &Value,
    prefix: &str,
    digit_prefix: &str,
) {
    let first = str_of(&json["preferences"]["identity"]["choices"][0]);
    let density = &json["identities"][first]["density"]["tokens"];
    let mut plain = Vec::new();
    let mut parted = Vec::new();
    for token in arr(list) {
        let name = str_of(&token["name"]);
        let field = field(name, prefix, digit_prefix);
        let value = if token["density"] == true {
            &named(density, name)["comfortable"]
        } else {
            &token["value"]
        };
        if value.is_object() {
            for part in keys(value) {
                parted.push(format!(
                    "({name:?}, {part:?}) => Some(self.{field}.{}),\n",
                    snake(part)
                ));
            }
        } else {
            plain.push(format!("{name:?} => Some(self.{field}),\n"));
        }
    }
    out.push_str(&format!(
        "impl {ty} {{\n/// A length by its token name (`{prefix}…`); `None` for a name it doesn't have or a \
         token with parts.\n#[must_use]\npub fn length(&self, name: &str) -> Option<Pixels> {{\nmatch name {{\n{}\
         _ => None,\n}}\n}}\n",
        plain.concat()
    ));
    if !parted.is_empty() {
        out.push_str(&format!(
            "\n/// A part of a token with parts, by the token's and the part's names.\n\
             #[must_use]\npub fn part(&self, name: &str, part: &str) -> Option<Pixels> {{\n\
             match (name, part) {{\n{}_ => None,\n}}\n}}\n",
            parted.concat()
        ));
    }
    out.push_str("}\n\n");
}

/// The part structs of the fixed tokens in `list` whose value has named parts.
fn fixed_parts(out: &mut String, list: &Value) {
    for token in arr(list) {
        if token["density"] != true && token["value"].is_object() {
            part_struct(
                out,
                str_of(&token["name"]),
                &token["value"],
                str_of(&token["usage"]),
            );
        }
    }
}

/// A struct for a token whose value has named parts (`size-switch`).
fn part_struct(out: &mut String, name: &str, value: &Value, usage: &str) {
    out.push_str(&doc(usage));
    out.push_str(&format!(
        "#[derive(Debug, Clone, Copy, PartialEq)]\npub struct {} {{\n",
        pascal(name)
    ));
    for key in keys(value) {
        out.push_str(&format!("pub {}: Pixels,\n", snake(key)));
    }
    out.push_str("}\n\n");
}

/// The value expression of a part struct.
fn parts(name: &str, value: &Value) -> String {
    let fields: Vec<String> = keys(value)
        .iter()
        .map(|key| format!("{}: {}", snake(key), px(&value[key.as_str()])))
        .collect();
    format!("{} {{ {} }}", pascal(name), fields.join(", "))
}

fn scale(list: &Value, prefix: &str, digit_prefix: &str, parted: &[String]) -> Vec<Entry> {
    let mut entries = Vec::new();
    for token in arr(list) {
        let name = str_of(&token["name"]);
        let field = field(name, prefix, digit_prefix);
        let usage = str_of(&token["usage"]).to_owned();
        let value = &token["value"];
        let (ty, expr) = if token["density"] == true {
            let ty = if parted.iter().any(|p| p == name) {
                pascal(name)
            } else {
                "Pixels".into()
            };
            (ty, format!("d.{}", snake(name)))
        } else if value.is_object() {
            (pascal(name), parts(name, value))
        } else {
            ("Pixels".to_owned(), px(value))
        };
        entries.push((field.clone(), ty, expr, usage.clone()));
        if let Some(range) = token.get("range") {
            for end in ["min", "max"] {
                let about = format!("The smallest or largest `{name}` a person may drag to.");
                entries.push((
                    format!("{field}_{end}"),
                    "Pixels".into(),
                    px(&range[end]),
                    about,
                ));
            }
        }
    }
    entries
}

fn sizes_extra(shared: &Value) -> Vec<Entry> {
    let presence: Vec<String> = arr(&shared["size"]["presence"])
        .iter()
        .map(|row| {
            let up_to = arr(&row["avatars"]).iter().map(num).fold(0.0, f64::max);
            format!(
                "PresenceSize {{ up_to: px({}), badge: {}, ring: {} }}",
                super::text::float_of(up_to),
                length(shared, &row["badge"]),
                length(shared, &row["ring"])
            )
        })
        .collect();
    let rows = presence.len();
    vec![
        (
            "presence".into(),
            format!("[PresenceSize; {rows}]"),
            format!("[{}]", presence.join(", ")),
            "Presence badges by avatar size, smallest first.".into(),
        ),
        (
            "min_target".into(),
            "Pixels".into(),
            px(&shared["size"]["min_target"]),
            "The smallest pointer target.".into(),
        ),
    ]
}

/// A length: a number, or the name of a density token (read from the density set `d`).
fn length(shared: &Value, value: &Value) -> String {
    match value.as_str() {
        Some(name) => {
            let density = arr(&shared["density"]["tokens"]).iter().any(|t| t == name);
            assert!(
                density,
                "{name}: only density tokens may stand for a length here"
            );
            format!("d.{}", snake(name))
        }
        None => px(value),
    }
}

/// The layout rules that are plain numbers: lengths, or fractions of the window.
fn layout_extra(shared: &Value) -> Vec<Entry> {
    let mut entries = Vec::new();
    flatten(&shared["layout"]["rules"], "", &mut entries);
    // A size class's own numeric rules, named after it (`short_composer_max_fraction`).
    for class in arr(&shared["layout"]["size_classes"]) {
        if class["rules"].is_object() {
            flatten(&class["rules"], &snake(str_of(&class["id"])), &mut entries);
        }
    }
    entries
}

fn flatten(value: &Value, path: &str, out: &mut Vec<Entry>) {
    for key in keys(value) {
        let item = &value[key.as_str()];
        let name = if path.is_empty() {
            snake(key)
        } else {
            format!("{path}_{}", snake(key))
        };
        if item.is_object() {
            flatten(item, &name, out);
        } else if item.is_number() {
            let about = format!("Layout rule `{}`.", name.replace('_', " "));
            if name.ends_with("fraction") {
                out.push((name, "f32".into(), float(item), about));
            } else {
                out.push((name, "Pixels".into(), px(item), about));
            }
        }
    }
}

fn emit_scale(out: &mut String, name: &str, about: &str, entries: &[Entry], extra: &[Entry]) {
    out.push_str(&doc(about));
    out.push_str(&format!(
        "#[derive(Debug, Clone, Copy, PartialEq)]\npub struct {name} {{\n"
    ));
    for (field, ty, _, usage) in entries.iter().chain(extra) {
        out.push_str(&doc(usage));
        out.push_str(&format!("pub {field}: {ty},\n"));
    }
    out.push_str("}\n\n");
    out.push_str(&format!(
        "impl {name} {{\n/// The fixed values with the density ones from `d`.\n#[must_use]\n\
         pub const fn new(d: &DensitySet) -> Self {{\nSelf {{\n"
    ));
    for (field, _, expr, _) in entries.iter().chain(extra) {
        out.push_str(&format!("{field}: {expr},\n"));
    }
    out.push_str("}\n}\n}\n\n");
}
