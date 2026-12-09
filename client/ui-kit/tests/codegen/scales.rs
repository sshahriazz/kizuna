//! Space, sizes and layout (fixed values and the density ones), and the shared motion values.

use serde_json::Value;

use super::text::{doc, field, float, header, millis, pascal, px, snake};
use super::{arr, keys, named, num, str_of};

/// `density.rs` (the density set and space), `sizes.rs` (sizes and layout) and
/// `motion_values.rs` (icon and emoji motion, the shared constants).
pub fn scales_files(json: &Value) -> [(&'static str, String); 3] {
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
        "Space",
        &shared["space"]["tokens"],
        "space-",
        "s",
        &parted,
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
        "Sizes",
        &shared["size"]["tokens"],
        "size-",
        "s",
        &parted,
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
        "Layout",
        &shared["layout"]["tokens"],
        "layout-",
        "l",
        &parted,
    );
    let mut motion = header();
    motion.push_str("use std::time::Duration;\n\nuse gpui::{Pixels, px};\n\nuse crate::tokens::SpringEpsilon;\n\n");
    icon_motion(&mut motion, json);
    shared_motion(&mut motion, json);
    [
        ("density.rs", density),
        ("sizes.rs", sizes),
        ("motion_values.rs", motion),
    ]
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
    ty: &str,
    list: &Value,
    prefix: &str,
    digit_prefix: &str,
    parted: &[String],
) {
    out.push_str(&format!(
        "impl {ty} {{\n/// A length by its token name (`{prefix}…`); `None` for a name it doesn't have or a \
         token with parts.\n#[must_use]\npub fn length(&self, name: &str) -> Option<Pixels> {{\nmatch name {{\n"
    ));
    for token in arr(list) {
        let name = str_of(&token["name"]);
        let plain = if token["density"] == true {
            !parted.iter().any(|p| p == name)
        } else {
            !token["value"].is_object()
        };
        if plain {
            out.push_str(&format!(
                "{name:?} => Some(self.{}),\n",
                field(name, prefix, digit_prefix)
            ));
        }
    }
    out.push_str("_ => None,\n}\n}\n}\n\n");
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

/// Rust type and expression for a value with a unit.
fn typed(unit: &str, value: &Value) -> (&'static str, String) {
    match unit {
        "px" => ("Pixels", px(value)),
        "deg" | "scale" | "fps" => ("f32", float(value)),
        "ms" => ("Duration", millis(value)),
        "count" => ("u32", format!("{}", num(value) as u32)),
        other => panic!("unknown unit {other}"),
    }
}

/// The icon motion values: shared names, each identity's values (docs/04 §8.6).
fn icon_motion(out: &mut String, json: &Value) {
    let first = str_of(&json["preferences"]["identity"]["choices"][0]);
    let own = &json["identities"][first]["motion"]["icon"];
    out.push_str(&doc("The icons' micro-animation values (docs/04 §8.6)."));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq)]\npub struct IconMotion {\n");
    let mut times = Vec::new();
    for token in arr(&json["shared"]["motion"]["icon"]) {
        let name = str_of(&token["name"]);
        let unit = token
            .get("unit")
            .unwrap_or_else(|| &named(own, name)["unit"]);
        let (ty, _) = typed(str_of(unit), &Value::from(0));
        out.push_str(&doc(&format!(
            "{} ({})",
            str_of(&token["usage"]),
            str_of(unit)
        )));
        out.push_str(&format!("pub {}: {ty},\n", field(name, "icon-", "i")));
        if ty == "Duration" {
            times.push(field(name, "icon-", "i"));
        }
    }
    out.push_str("}\n\n");
    without_time(out, "IconMotion", &times);
}

/// `without_time()`: the same values with every `Duration` zeroed (tests zero motion).
fn without_time(out: &mut String, name: &str, times: &[String]) {
    let body = if times.is_empty() {
        "self".to_owned()
    } else {
        let zeroed: Vec<String> = times
            .iter()
            .map(|t| format!("{t}: Duration::ZERO"))
            .collect();
        format!("Self {{ {}, ..self }}", zeroed.join(", "))
    };
    out.push_str(&format!(
        "impl {name} {{\n/// The same values with every time zeroed.\n#[must_use]\n\
         pub const fn without_time(self) -> Self {{ {body} }}\n}}\n\n"
    ));
}

pub fn icon_motion_value(json: &Value, id: &str) -> String {
    let own = &json["identities"][id]["motion"]["icon"];
    let fields: Vec<String> = arr(&json["shared"]["motion"]["icon"])
        .iter()
        .map(|token| {
            let name = str_of(&token["name"]);
            let source = if token.get("value").is_some() {
                token
            } else {
                named(own, name)
            };
            let (_, expr) = typed(str_of(&source["unit"]), &source["value"]);
            format!("{}: {expr}", field(name, "icon-", "i"))
        })
        .collect();
    format!("IconMotion {{ {} }}", fields.join(", "))
}

fn shared_motion(out: &mut String, json: &Value) {
    let motion = &json["shared"]["motion"];
    out.push_str(&doc("Animated emoji (docs/04 §8.8)."));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq)]\npub struct EmojiMotion {\n");
    let mut values = Vec::new();
    let mut times = Vec::new();
    for token in arr(&motion["emoji"]) {
        let name = field(str_of(&token["name"]), "emoji-", "e");
        let (ty, expr) = typed(str_of(&token["unit"]), &token["value"]);
        out.push_str(&doc(str_of(&token["usage"])));
        out.push_str(&format!("pub {name}: {ty},\n"));
        values.push(format!("{name}: {expr}"));
        if ty == "Duration" {
            times.push(name);
        }
    }
    out.push_str("}\n\n");
    without_time(out, "EmojiMotion", &times);
    out.push_str("/// Animated emoji, the same in every identity.\n");
    out.push_str(&format!(
        "pub const EMOJI: EmojiMotion = EmojiMotion {{ {} }};\n\n",
        values.join(", ")
    ));
    let scaling = &json["shared"]["type"]["scaling"];
    out.push_str(&format!(
        "/// The font-size setting's range (docs/04 §3.2, user scaling).\npub const TEXT_SCALE: [f32; 2] = [{}, {}];\n\n",
        float(&scaling["min"]),
        float(&scaling["max"])
    ));
    let e = &motion["spring_epsilon"];
    out.push_str("/// When a spring counts as settled, in every identity.\n");
    out.push_str(&format!(
        "pub const SPRING_EPSILON: SpringEpsilon = SpringEpsilon {{ size: {}, offset: {}, opacity: {} }};\n",
        px(&e["size_px"]),
        px(&e["offset_px"]),
        float(&e["opacity"])
    ));
}
