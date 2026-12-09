//! `motion_values.rs`: the motion values that are not per-token sets (docs/04 §7.2, §8.6,
//! §8.8): icon and emoji motion, movement, loops, reduce motion, the rules, and the shared
//! constants. Every key of these JSON sections is either written or named here as a reference
//! to a token that is checked to exist; an unknown key fails the generator.

use serde_json::Value;

use super::text::{doc, field, float, header, millis, px, snake};
use super::{arr, keys, named, names, num, str_of};

pub fn motion_file(json: &Value) -> String {
    let mut out = header();
    out.push_str(
        "use std::time::Duration;\n\nuse gpui::{Easing, Pixels, px};\n\n\
         use crate::tokens::SpringEpsilon;\n\n",
    );
    icon_motion(&mut out, json);
    emoji(&mut out, json);
    movement(&mut out, json);
    loops(&mut out, json);
    reduce_motion(&mut out, json);
    rules(&mut out, json);
    constants(&mut out, json);
    out
}

/// `(field, type, value expression, doc)`.
type Field = (String, String, String, String);

/// Rust type and expression for a value with a unit.
fn typed(unit: &str, value: &Value) -> (&'static str, String) {
    match unit {
        "px" => ("Pixels", px(value)),
        "deg" | "scale" | "fps" | "alpha" => ("f32", float(value)),
        "ms" => ("Duration", millis(value)),
        "count" => ("u32", format!("{}", num(value) as u32)),
        other => panic!("unknown unit {other}"),
    }
}

/// What a field becomes when tests zero motion, if anything: times, and the emoji clock's
/// frame rate (docs/04 §8.8.3: zero stops every play).
fn zero(ty: &str, unit: &str) -> Option<&'static str> {
    match (ty, unit) {
        ("Duration", _) => Some("Duration::ZERO"),
        (_, "fps") => Some("0.0"),
        _ => None,
    }
}

/// A struct, its `without_time()` and (with `constant`) a const holding its values.
fn emit(
    out: &mut String,
    name: &str,
    about: &str,
    fields: &[Field],
    zeroed: &[(String, &str)],
    constant: Option<&str>,
) {
    out.push_str(&doc(about));
    out.push_str(&format!(
        "#[derive(Debug, Clone, Copy, PartialEq)]\npub struct {name} {{\n"
    ));
    for (field, ty, _, usage) in fields {
        out.push_str(&doc(usage));
        out.push_str(&format!("pub {field}: {ty},\n"));
    }
    out.push_str("}\n\n");
    if !zeroed.is_empty() {
        let set: Vec<String> = zeroed.iter().map(|(f, z)| format!("{f}: {z}")).collect();
        let rest = if zeroed.len() < fields.len() {
            ", ..self"
        } else {
            ""
        };
        out.push_str(&format!(
            "impl {name} {{\n/// The same values with every time zeroed (tests).\n#[must_use]\n\
             pub const fn without_time(self) -> Self {{ Self {{ {}{rest} }} }}\n}}\n\n",
            set.join(", ")
        ));
    }
    if let Some(constant) = constant {
        let values: Vec<String> = fields
            .iter()
            .map(|(f, _, e, _)| format!("{f}: {e}"))
            .collect();
        out.push_str(&format!(
            "/// The same in every identity.\npub const {constant}: {name} = {name} {{ {} }};\n\n",
            values.join(", ")
        ));
    }
}

/// Fails on a key the generator doesn't know, so no value is dropped silently.
fn known(item: &Value, allowed: &[&str], what: &str) {
    for key in keys(item) {
        assert!(
            allowed.contains(&key.as_str()),
            "{what}: unknown key {key:?}: generate it or skip it"
        );
    }
}

fn shared_names(json: &Value, set: &str) -> Vec<String> {
    names(&json["shared"]["motion"][set])
}

fn must_name(json: &Value, set: &str, token: &Value, what: &str) {
    let token = str_of(token);
    assert!(
        shared_names(json, set).iter().any(|n| n == token),
        "{what}: no {set} token {token}"
    );
}

/// The icons' micro-animation values: shared names, each identity's values (docs/04 §8.6).
fn icon_motion(out: &mut String, json: &Value) {
    let first = str_of(&json["preferences"]["identity"]["choices"][0]);
    let own = &json["identities"][first]["motion"]["icon"];
    let mut fields = Vec::new();
    let mut zeroed = Vec::new();
    for token in arr(&json["shared"]["motion"]["icon"]) {
        let name = str_of(&token["name"]);
        let unit = str_of(
            token
                .get("unit")
                .unwrap_or_else(|| &named(own, name)["unit"]),
        );
        let (ty, _) = typed(unit, &Value::from(0));
        let f = field(name, "icon-", "i");
        if let Some(z) = zero(ty, unit) {
            zeroed.push((f.clone(), z));
        }
        fields.push((
            f,
            ty.to_owned(),
            String::new(),
            format!("{} ({unit})", str_of(&token["usage"])),
        ));
    }
    emit(
        out,
        "IconMotion",
        "The icons' micro-animation values (docs/04 §8.6).",
        &fields,
        &zeroed,
        None,
    );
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

/// Animated emoji (docs/04 §8.8).
fn emoji(out: &mut String, json: &Value) {
    let mut fields = Vec::new();
    let mut zeroed = Vec::new();
    for token in arr(&json["shared"]["motion"]["emoji"]) {
        known(token, &["name", "value", "unit", "usage"], "emoji");
        let f = field(str_of(&token["name"]), "emoji-", "e");
        let unit = str_of(&token["unit"]);
        let (ty, expr) = typed(unit, &token["value"]);
        if let Some(z) = zero(ty, unit) {
            zeroed.push((f.clone(), z));
        }
        fields.push((f, ty.to_owned(), expr, str_of(&token["usage"]).to_owned()));
    }
    let about = "Animated emoji (docs/04 §8.8). Zeroed, `fps` is 0: the clock stops every play.";
    emit(out, "EmojiMotion", about, &fields, &zeroed, Some("EMOJI"));
}

/// The fixed entrance distances and limits of §7.2.4's movement table. Rows that name a
/// token, a spring or an icon value are checked to name one that exists.
fn movement(out: &mut String, json: &Value) {
    let icon = names(&json["shared"]["motion"]["icon"]);
    let mut fields = Vec::new();
    for row in arr(&json["shared"]["motion"]["movement"]) {
        let what = str_of(&row["what"]);
        known(
            row,
            &[
                "what",
                "how",
                "px",
                "max_px",
                "direction",
                "token",
                "spring",
                "travel",
                "values",
                "scale_from",
                "scale_to",
            ],
            what,
        );
        if let Some(token) = row.get("token") {
            must_name(json, "moves", token, what);
        }
        if let Some(spring) = row.get("spring") {
            must_name(json, "springs", spring, what);
        }
        if let Some(from) = row.get("scale_from") {
            assert!(
                icon.iter().any(|n| n == str_of(from)),
                "{what}: no icon value {from}"
            );
        }
        let how = str_of(&row["how"]);
        let direction = row
            .get("direction")
            .map_or(String::new(), |d| format!(", {}", str_of(d)));
        if let Some(value) = row.get("px") {
            let usage = format!("`{what}`: {how}{direction}.");
            fields.push((snake(what), "Pixels".to_owned(), px(value), usage));
        }
        if let Some(value) = row.get("max_px") {
            let usage = format!("`{what}`: {how}, at most this far.");
            fields.push((
                format!("{}_max", snake(what)),
                "Pixels".to_owned(),
                px(value),
                usage,
            ));
        }
    }
    let about = "Fixed entrance distances of the movement table (docs/04 §7.2.4); the other rows use \
                 `move-*` tokens and springs.";
    emit(out, "Movement", about, &fields, &[], Some("MOVEMENT"));
}

/// The loops (docs/04 §7.2.6): typing dots, skeleton, spinner.
fn loops(out: &mut String, json: &Value) {
    out.push_str(&doc(
        "One loop's values. Its period and curve are the duration and easing tokens it names.",
    ));
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq)]\npub struct LoopMotion {\n\
         /// The opacity it swings between, if it fades.\npub opacity: Option<[f32; 2]>,\n\
         /// The delay between neighbours (typing dots).\npub stagger: Duration,\n\
         /// Its frame-rate cap.\npub max_fps: u32,\n\
         /// Its SVG easing, where it runs as an SVG transformation.\npub svg_easing: Option<Easing>,\n\
         /// Under reduce motion it holds still at this opacity; `None`: a still icon with its text label.\n\
         pub reduced_opacity: Option<f32>,\n}\n\n\
         impl LoopMotion {\n/// The same values with every time zeroed (tests).\n#[must_use]\n\
         pub const fn without_time(self) -> Self { Self { stagger: Duration::ZERO, ..self } }\n}\n\n",
    );
    let mut fields = Vec::new();
    for item in arr(&json["shared"]["motion"]["loops"]) {
        let name = str_of(&item["name"]);
        known(
            item,
            &[
                "name",
                "period",
                "easing",
                "opacity",
                "alpha",
                "stagger_ms",
                "max_fps",
                "svg_easing",
                "reduced",
            ],
            name,
        );
        let period = &item["period"];
        assert!(
            shared_names(json, "durations")
                .iter()
                .any(|n| n == str_of(period)),
            "{name}: no {period}"
        );
        must_name(json, "easings", &item["easing"], name);
        let range = item.get("opacity").or_else(|| item.get("alpha"));
        let opacity = range.map_or("None".to_owned(), |r| {
            let r = arr(r);
            format!("Some([{}, {}])", float(&r[0]), float(&r[1]))
        });
        let reduced = &item["reduced"];
        known(reduced, &["opacity", "static", "with_label"], name);
        let reduced_opacity = reduced
            .get("opacity")
            .map_or("None".to_owned(), |o| format!("Some({})", float(o)));
        assert!(
            reduced.get("opacity").is_some() || reduced["static"] == true,
            "{name}: reduced how?"
        );
        let svg = item.get("svg_easing").map_or("None".to_owned(), |e| {
            format!("Some(Easing::{})", str_of(e))
        });
        let stagger = item
            .get("stagger_ms")
            .map_or("Duration::ZERO".to_owned(), millis);
        let value = format!(
            "LoopMotion {{ opacity: {opacity}, stagger: {stagger}, max_fps: {}, svg_easing: {svg}, \
             reduced_opacity: {reduced_opacity} }}",
            num(&item["max_fps"]) as u32
        );
        let usage = format!(
            "{name}: period `{}`, curve `{}`.",
            str_of(period),
            str_of(&item["easing"])
        );
        fields.push((snake(name), "LoopMotion".to_owned(), value, usage));
    }
    let zeroed: Vec<(String, String)> = fields
        .iter()
        .map(|(f, ..)| (f.clone(), format!("self.{f}.without_time()")))
        .collect();
    let zeroed: Vec<(String, &str)> = zeroed
        .iter()
        .map(|(f, z)| (f.clone(), z.as_str()))
        .collect();
    emit(
        out,
        "Loops",
        "The loops (docs/04 §7.2.6).",
        &fields,
        &zeroed,
        Some("LOOPS"),
    );
}

/// Reduce motion (docs/04 §7.2.5): the values that are not tokens elsewhere.
fn reduce_motion(out: &mut String, json: &Value) {
    let reduce = &json["shared"]["motion"]["reduce_motion"];
    known(reduce, &["fade", "rules", "springs"], "reduce_motion");
    let fade = &reduce["fade"];
    known(
        fade,
        &["duration", "easing", "property", "driver"],
        "reduce_motion.fade",
    );
    must_name(json, "durations", &fade["duration"], "the reduced fade");
    must_name(json, "easings", &fade["easing"], "the reduced fade");
    let icon = names(&json["shared"]["motion"]["icon"]);
    let loops = &json["shared"]["motion"]["loops"];
    let mut fields = Vec::new();
    for rule in arr(&reduce["rules"]) {
        let what = str_of(&rule["what"]);
        known(
            rule,
            &[
                "what",
                "becomes",
                "hold_ms",
                "colour",
                "in_out",
                "hold",
                "typing_dots_opacity",
                "skeleton_opacity",
                "spinner",
            ],
            what,
        );
        for key in ["in_out", "hold"] {
            if let Some(token) = rule.get(key) {
                assert!(
                    icon.iter().any(|n| n == str_of(token)),
                    "{what}: no icon value {token}"
                );
            }
        }
        for (key, item) in [
            ("typing_dots_opacity", "typing-dots"),
            ("skeleton_opacity", "skeleton"),
        ] {
            if let Some(value) = rule.get(key) {
                assert_eq!(
                    &named(loops, item)["reduced"]["opacity"],
                    value,
                    "{what}: {key} vs loops"
                );
            }
        }
        if let Some(hold) = rule.get("hold_ms") {
            assert!(fields.is_empty(), "one held tint");
            let usage = format!("{what}: held this long, then gone.");
            fields.push((
                "tint_hold".to_owned(),
                "Duration".to_owned(),
                millis(hold),
                usage,
            ));
        }
    }
    let zeroed = [("tint_hold".to_owned(), "Duration::ZERO")];
    let about = "Reduce motion's own values (docs/04 §7.2.5); the reduced fade is `duration-reduced` \
                 with `ease-linear`, and springs snap.";
    emit(
        out,
        "ReduceMotion",
        about,
        &fields,
        &zeroed,
        Some("REDUCE_MOTION"),
    );
}

/// The motion rules with values (docs/04 §7.2).
fn rules(out: &mut String, json: &Value) {
    let rules = &json["shared"]["motion"]["rules"];
    known(
        rules,
        &[
            "max_move_px",
            "icon_max_move_px",
            "exit_ratio",
            "badge_debounce_ms",
            "arrival_tint_quiet_ms",
            "tests_zero_tokens",
        ],
        "rules",
    );
    let mut fields = Vec::new();
    let mut zeroed = Vec::new();
    for key in keys(rules) {
        let value = &rules[key.as_str()];
        if let Some(name) = key.strip_suffix("_px") {
            fields.push((
                name.to_owned(),
                "Pixels".to_owned(),
                px(value),
                format!("`{key}`."),
            ));
        } else if let Some(name) = key.strip_suffix("_ms") {
            fields.push((
                name.to_owned(),
                "Duration".to_owned(),
                millis(value),
                format!("`{key}`."),
            ));
            zeroed.push((name.to_owned(), "Duration::ZERO"));
        }
    }
    let about = "Motion rules with values (docs/04 §7.2): the movement caps, the badge debounce and \
                 the quiet before an arrival tints.";
    emit(
        out,
        "MotionRules",
        about,
        &fields,
        &zeroed,
        Some("MOTION_RULES"),
    );
}

fn constants(out: &mut String, json: &Value) {
    let scaling = &json["shared"]["type"]["scaling"];
    out.push_str(&format!(
        "/// The font-size setting's range (docs/04 §3.2, user scaling).\npub const TEXT_SCALE: [f32; 2] = [{}, {}];\n\n",
        float(&scaling["min"]),
        float(&scaling["max"])
    ));
    let e = &json["shared"]["motion"]["spring_epsilon"];
    known(e, &["size_px", "offset_px", "opacity"], "spring_epsilon");
    out.push_str("/// When a spring counts as settled, in every identity.\n");
    out.push_str(&format!(
        "pub const SPRING_EPSILON: SpringEpsilon = SpringEpsilon {{ size: {}, offset: {}, opacity: {} }};\n",
        px(&e["size_px"]),
        px(&e["offset_px"]),
        float(&e["opacity"])
    ));
}
