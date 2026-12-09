//! Token sets: one generic struct per token group, a field per token, so the same names hold
//! the raw values (`ColorSet<[Hex; 4]>`) and the resolved ones (`ColorSet<Hsla>`).

use serde_json::Value;

use super::text::{doc, field, header, snake, string};
use super::{arr, keys, names, str_of};

/// A field of a set: `(rust name, token name, doc)`.
pub type Field = (String, String, String);

pub fn colors_file(json: &Value) -> String {
    let fields = arr(&json["shared"]["color"]["tokens"])
        .iter()
        .map(|t| {
            let name = str_of(&t["name"]);
            (snake(name), name.to_owned(), str_of(&t["usage"]).to_owned())
        })
        .collect::<Vec<_>>();
    let mut out = header();
    emit(
        &mut out,
        "ColorSet",
        "Every colour token (docs/04 §2.2), by name. Each identity gives the values.",
        &fields,
    );
    out
}

/// `shape_sets.rs` (radii, corners, lines, shadows), `motion_sets.rs` (durations, delays,
/// moves, easings, springs) and `type_set.rs` (the type ramp).
pub fn sets_files(json: &Value) -> [(&'static str, String); 3] {
    let shared = &json["shared"];
    let motion = &shared["motion"];
    let shape: [(&str, &str, Vec<Field>); 4] = [
        (
            "RadiusSet",
            "Corner radii (docs/04 §4, Radii).",
            simple(&shared["radius"]["tokens"], "radius-", "r"),
        ),
        (
            "CornerSet",
            "Corners of avatars, tiles and pills: `min(fraction × size, max)`.",
            simple(&shared["corner"]["tokens"], "corner-", "c"),
        ),
        (
            "LineSet",
            "Line widths (docs/04 §4, Lines); each is drawn inside the bounds.",
            lines(&shared["line"]["tokens"]),
        ),
        (
            "ShadowSet",
            "Shadow lists by elevation and purpose (docs/04 §4.1).",
            simple(&shared["elevation"]["tokens"], "shadow-", "level_"),
        ),
    ];
    let timing: [(&str, &str, Vec<Field>); 5] = [
        (
            "DurationSet",
            "Durations, by distance and size (docs/04 §7.2.1).",
            simple(&motion["durations"], "duration-", "d"),
        ),
        (
            "DelaySet",
            "Waits before something happens (docs/04 §7.2.1).",
            simple(&motion["delays"], "delay-", "d"),
        ),
        (
            "MoveSet",
            "How far things travel as they enter (docs/04 §7.2.4).",
            simple(&motion["moves"], "move-", "m"),
        ),
        (
            "EasingSet",
            "Easing curves (docs/04 §7.2.2).",
            simple(&motion["easings"], "ease-", "e"),
        ),
        (
            "SpringSet",
            "Springs (docs/04 §7.2.3).",
            simple(&motion["springs"], "spring-", "s"),
        ),
    ];
    let file = |sets: &[(&str, &str, Vec<Field>)]| {
        let mut out = header();
        for (name, about, fields) in sets {
            emit(&mut out, name, about, fields);
        }
        out
    };
    let type_set = [(
        "TypeSet",
        "The type ramp's roles and their named variants (docs/04 §3.2).",
        type_fields(json),
    )];
    [
        ("shape_sets.rs", file(&shape) + &level_edges(json)),
        ("motion_sets.rs", file(&timing)),
        ("type_set.rs", file(&type_set)),
    ]
}

/// Fields named after the tokens, less `prefix`, documented with their usage.
fn simple(list: &Value, prefix: &str, digit_prefix: &str) -> Vec<Field> {
    arr(list)
        .iter()
        .map(|t| {
            let name = str_of(&t["name"]);
            let usage = t["usage"].as_str().unwrap_or("");
            (
                field(name, prefix, digit_prefix),
                name.to_owned(),
                usage.to_owned(),
            )
        })
        .collect()
}

fn lines(list: &Value) -> Vec<Field> {
    arr(list)
        .iter()
        .map(|t| {
            let name = str_of(&t["name"]);
            let usage = format!("{} (in {}).", str_of(&t["usage"]), str_of(&t["color"]));
            (field(name, "line-", "l"), name.to_owned(), usage)
        })
        .collect()
}

/// A role or a variant of the ramp: `(field, role, variant)`.
pub fn type_entries(json: &Value) -> Vec<(String, String, Option<String>)> {
    let shared = &json["shared"]["type"];
    let mut entries: Vec<_> = names(&shared["roles"])
        .into_iter()
        .map(|role| (snake(&role), role, None))
        .collect();
    let variants = &shared["variants"];
    for role in names(&shared["roles"]) {
        if variants.get(&role).is_none() {
            continue;
        }
        let mut seen: Vec<String> = Vec::new();
        for kind in keys(&variants[&role]) {
            for variant in arr(&variants[&role][kind]) {
                let variant = str_of(variant).to_owned();
                if !seen.contains(&variant) {
                    seen.push(variant);
                }
            }
        }
        seen.sort();
        for variant in seen {
            let field = format!("{}_{}", snake(&role), snake(&variant));
            entries.push((field, role.clone(), Some(variant)));
        }
    }
    entries
}

fn type_fields(json: &Value) -> Vec<Field> {
    let usages = &json["shared"]["type"]["roles"];
    type_entries(json)
        .into_iter()
        .map(|(field, role, variant)| {
            let usage = str_of(&super::named(usages, &role)["usage"]);
            match variant {
                None => (field, role, usage.to_owned()),
                Some(variant) => {
                    let about = format!("`{role}`'s `{variant}` variant. {usage}");
                    (field, format!("{role}/{variant}"), about)
                }
            }
        })
        .collect()
}

/// A generic struct with a field per token, its names, lookup by name and `map`.
pub fn emit(out: &mut String, name: &str, about: &str, fields: &[Field]) {
    let count = fields.len();
    out.push_str(&doc(about));
    out.push_str(&format!(
        "#[derive(Debug, Clone, Copy, PartialEq)]\npub struct {name}<T> {{\n"
    ));
    for (field, _, usage) in fields {
        out.push_str(&doc(usage));
        out.push_str(&format!("pub {field}: T,\n"));
    }
    out.push_str("}\n\n");
    out.push_str(&format!("impl<T> {name}<T> {{\n"));
    out.push_str("/// The tokens' names, in field order.\n");
    let list: Vec<String> = fields.iter().map(|(_, token, _)| string(token)).collect();
    out.push_str(&format!(
        "pub const NAMES: [&'static str; {count}] = [{}];\n\n",
        list.join(", ")
    ));
    out.push_str("/// The fields, in [`Self::NAMES`]'s order.\n#[must_use]\n");
    let refs: Vec<String> = fields
        .iter()
        .map(|(field, _, _)| format!("&self.{field}"))
        .collect();
    out.push_str(&format!(
        "pub const fn fields(&self) -> [&T; {count}] {{ [{}] }}\n\n",
        refs.join(", ")
    ));
    out.push_str(
        "/// The value of the token called `name`.\n#[must_use]\n\
         pub fn get(&self, name: &str) -> Option<&T> {\n\
         let index = Self::NAMES.iter().position(|n| *n == name)?;\n\
         self.fields().into_iter().nth(index)\n}\n\n",
    );
    out.push_str("/// The same tokens with each value mapped.\n#[must_use]\n");
    out.push_str(&format!(
        "pub fn map<U>(&self, mut f: impl FnMut(&T) -> U) -> {name}<U> {{\n{name} {{\n"
    ));
    for (field, _, _) in fields {
        out.push_str(&format!("{field}: f(&self.{field}),\n"));
    }
    out.push_str("}\n}\n}\n\n");
}

/// `ColorSet::level_edge`: the edge colour of each elevation level's surfaces, per theme
/// (`shared.elevation.levels[].edge`; docs/04 §4.1).
fn level_edges(json: &Value) -> String {
    let themes: Vec<&str> = arr(&json["themes"])
        .iter()
        .map(|t| str_of(&t["id"]))
        .collect();
    let mut arms = Vec::new();
    for (index, level) in arr(&json["shared"]["elevation"]["levels"])
        .iter()
        .enumerate()
    {
        assert_eq!(level["level"], index, "levels are in order");
        let edge = &level["edge"];
        if edge.is_null() {
            continue;
        }
        for (theme, id) in themes.iter().enumerate() {
            arms.push(format!(
                "({index}, {theme}) => Some(&self.{}),",
                snake(str_of(&edge[*id]))
            ));
        }
    }
    format!(
        "impl<T> super::ColorSet<T> {{\n/// The edge colour of elevation level `level`'s surfaces in theme `theme` (a \
         `Variant` index), if it has one (docs/04 §4.1).\n#[must_use]\n\
         pub const fn level_edge(&self, level: usize, theme: usize) -> Option<&T> {{\nmatch (level, theme) {{\n{}\n_ => None,\n}}\n}}\n}}\n",
        arms.join("\n")
    )
}
