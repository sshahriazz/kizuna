//! The `Identity` enum and each identity's data file.

use serde_json::Value;

use super::motion::icon_motion_value;
use super::sets::type_entries;
use super::text::{doc, field, float, header, hex, pascal, px, snake, string};
use super::{arr, keys, named, num, str_of};

pub fn enum_file(json: &Value, ids: &[String]) -> String {
    let default = str_of(&json["effective_default"]);
    assert_eq!(
        json["default_identity"], default,
        "default_identity is a slot: decide what the kit defaults to"
    );
    let mut out = header();
    out.push_str("use crate::tokens::{IdentityMeta, IdentityTokens};\n\n");
    out.push_str(&doc(
        "The built-in identities (docs/04 §0), in the order people are offered them.\n\
         The default is the effective default.",
    ));
    out.push_str(
        "#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]\npub enum Identity {\n",
    );
    for id in ids {
        let meta = &json["identities"][id]["meta"];
        out.push_str(&doc(&format!(
            "{} ({}, {}).",
            str_of(&meta["name"]),
            str_of(&meta["kanji"]),
            str_of(&meta["meaning"])
        )));
        if id == default {
            out.push_str("#[default]\n");
        }
        out.push_str(&format!("{},\n", pascal(id)));
    }
    out.push_str("}\n\nimpl Identity {\n");
    let all: Vec<String> = ids
        .iter()
        .map(|id| format!("Self::{}", pascal(id)))
        .collect();
    out.push_str(&format!(
        "pub const ALL: [Self; {}] = [{}];\n\n",
        ids.len(),
        all.join(", ")
    ));
    out.push_str(
        "/// Its stable id (stored in the person's preferences).\n#[must_use]\n\
         pub const fn id(self) -> &'static str {\nself.meta().id\n}\n\n\
         /// The identity with this id.\n#[must_use]\npub fn from_id(id: &str) -> Option<Self> {\n\
         Self::ALL.into_iter().find(|identity| identity.id() == id)\n}\n\n\
         /// Its name, for Settings → Appearance.\n#[must_use]\n\
         pub const fn name(self) -> &'static str {\nself.meta().name\n}\n\n\
         /// Its name in kanji.\n#[must_use]\npub const fn kanji(self) -> &'static str {\nself.meta().kanji\n}\n\n\
         /// What its name means.\n#[must_use]\n\
         pub const fn meaning(self) -> &'static str {\nself.meta().meaning\n}\n\n\
         const fn meta(self) -> &'static IdentityMeta {\n&self.tokens().meta\n}\n\n",
    );
    out.push_str(
        "/// Everything this identity gives. Only the kit reads it: screens get tokens through \
         `cx.theme()`, never from an identity.\n#[must_use]\npub(crate) const fn tokens(self) -> &'static IdentityTokens {\nmatch self {\n",
    );
    for id in ids {
        out.push_str(&format!("Self::{} => &super::{id}::TOKENS,\n", pascal(id)));
    }
    out.push_str("}\n}\n\n");
    out.push_str(
        "/// [`Self::tokens`] for the kit's own integration tests (the `test-support` feature).\n\
         #[cfg(feature = \"test-support\")]\n#[doc(hidden)]\n#[must_use]\n\
         pub const fn tokens_for_tests(self) -> &'static IdentityTokens {\nself.tokens()\n}\n}\n",
    );
    out
}

pub fn data_file(json: &Value, id: &str) -> String {
    let ident = &json["identities"][id];
    let meta = &ident["meta"];
    let mut out = header();
    out.push_str("use std::time::Duration;\n\nuse gpui::{Easing, SpringConfig, px};\n\n");
    out.push_str("use crate::tokens::*;\n\n");
    out.push_str(&format!(
        "/// {}.\npub static TOKENS: IdentityTokens = IdentityTokens {{\n",
        str_of(&meta["name"])
    ));
    out.push_str(&format!(
        "meta: IdentityMeta {{ id: {}, name: {}, kanji: {}, meaning: {} }},\n",
        string(id),
        string(str_of(&meta["name"])),
        string(str_of(&meta["kanji"])),
        string(str_of(&meta["meaning"]))
    ));
    out.push_str(&format!("colors: {},\n", colors(json, ident)));
    out.push_str(&format!("type_: {},\n", type_tokens(json, &ident["type"])));
    out.push_str(&format!(
        "radius: RadiusSet {{ {} }},\n",
        values(&ident["radius"]["tokens"], "radius-", |t| px(&t["value"]))
    ));
    out.push_str(&format!(
        "corner: CornerSet {{ {} }},\n",
        values(&ident["corner"]["tokens"], "corner-", corner)
    ));
    out.push_str(&format!(
        "line: LineSet {{ {} }},\n",
        values(&ident["line"]["tokens"], "line-", |t| px(&t["width"]))
    ));
    let density = &ident["density"]["tokens"];
    out.push_str(&format!(
        "density: [{}, {}],\n",
        density_set(json, density, "comfortable"),
        density_set(json, density, "compact")
    ));
    out.push_str(&format!(
        "shadows: {},\n",
        shadows(json, &ident["elevation"]["tokens"])
    ));
    out.push_str(&format!("motion: {},\n", motion(json, id)));
    out.push_str(&format!(
        "variants: {},\n",
        super::variants::value(json, id)
    ));
    let icons = &ident["icons"];
    // The people hues' names, the sixteen slots then yours ("Fuchsia (the accent)" is "Fuchsia").
    let people = &ident["color"]["people"];
    let hues: Vec<String> = arr(&people["names"])
        .iter()
        .map(|n| string(str_of(n).split(" (").next().unwrap_or_default()))
        .collect();
    assert_eq!(hues.len(), 17, "{id}: sixteen people hues and yours");
    out.push_str(&format!("hue_names: [{}],\n", hues.join(", ")));
    // The slots in hue order, as a colour choice lists them (G39).
    let order: Vec<String> = arr(&people["order"])
        .iter()
        .map(|n| n.as_u64().expect("a slot").to_string())
        .collect();
    assert_eq!(order.len(), 16, "{id}: the sixteen slots in hue order");
    out.push_str(&format!("people_order: [{}],\n", order.join(", ")));
    out.push_str(&format!(
        "icons: IconStyle {{ weight: {}, mark_weight: {}, active_weight: {} }},\n",
        weight(&icons["weight"]),
        weight(&icons["mark_weight"]),
        weight(&icons["active_weight"])
    ));
    out.push_str("};\n");
    out
}

fn themes(json: &Value) -> Vec<&str> {
    arr(&json["themes"])
        .iter()
        .map(|t| str_of(&t["id"]))
        .collect()
}

fn colors(json: &Value, ident: &Value) -> String {
    let own = &ident["color"]["tokens"];
    let fields: Vec<String> = arr(&json["shared"]["color"]["tokens"])
        .iter()
        .map(|t| {
            let name = str_of(&t["name"]);
            let value = &named(own, name)["value"];
            let per_theme: Vec<String> = themes(json)
                .iter()
                .map(|th| hex(str_of(&value[*th])))
                .collect();
            format!("{}: [{}]", snake(name), per_theme.join(", "))
        })
        .collect();
    format!("ColorSet {{ {} }}", fields.join(",\n"))
}

/// `field: value` for every token in `list`, in order.
fn values(list: &Value, prefix: &str, value: impl Fn(&Value) -> String) -> String {
    arr(list)
        .iter()
        .map(|t| format!("{}: {}", field(str_of(&t["name"]), prefix, "x"), value(t)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn corner(token: &Value) -> String {
    let max = if token["max"].is_null() {
        "None".to_owned()
    } else {
        format!("Some({})", px(&token["max"]))
    };
    format!(
        "Corner {{ fraction: {}, max: {max} }}",
        float(&token["fraction"])
    )
}

fn density_set(json: &Value, own: &Value, density: &str) -> String {
    let fields: Vec<String> = arr(&json["shared"]["density"]["tokens"])
        .iter()
        .map(|name| {
            let name = str_of(name);
            let value = &named(own, name)[density];
            let expr = if value.is_object() {
                let parts: Vec<String> = keys(value)
                    .iter()
                    .map(|k| format!("{}: {}", snake(k), px(&value[k.as_str()])))
                    .collect();
                format!("{} {{ {} }}", pascal(name), parts.join(", "))
            } else {
                px(value)
            };
            format!("{}: {expr}", snake(name))
        })
        .collect();
    format!("DensitySet {{ {} }}", fields.join(",\n"))
}

fn shadows(json: &Value, own: &Value) -> String {
    let fields: Vec<String> = arr(&json["shared"]["elevation"]["tokens"])
        .iter()
        .map(|t| {
            let name = str_of(&t["name"]);
            let layers = &named(own, name)["layers"];
            let per_theme: Vec<String> = themes(json)
                .iter()
                .map(|th| {
                    let list: Vec<String> = arr(&layers[*th]).iter().map(layer).collect();
                    format!("&[{}]", list.join(", "))
                })
                .collect();
            format!(
                "{}: [{}]",
                field(name, "shadow-", "level_"),
                per_theme.join(", ")
            )
        })
        .collect();
    format!("ShadowSet {{ {} }}", fields.join(",\n"))
}

fn layer(l: &Value) -> String {
    let geometry: Vec<String> = ["offset_x", "offset_y", "blur_radius", "spread_radius"]
        .iter()
        .map(|k| float(&l[*k]))
        .collect();
    format!(
        "ShadowLayer::new(ShadowRole::{}, [{}], {}, {})",
        pascal(str_of(&l["role"])),
        geometry.join(", "),
        l["inset"].as_bool().expect("inset is a bool"),
        hex(str_of(&l["rgba"]))
    )
}

fn type_tokens(json: &Value, ty: &Value) -> String {
    let face_of = |id: &str| {
        arr(&ty["faces"])
            .iter()
            .find(|f| f["id"] == id)
            .unwrap_or_else(|| panic!("no {id} face"))
    };
    let faces: Vec<String> = ["text", "title", "code"]
        .iter()
        .map(|id| format!("{id}: {}", face(face_of(id))))
        .collect();
    let roles: Vec<String> = type_entries(json)
        .into_iter()
        .map(|(field, role, variant)| {
            format!(
                "{field}: {}",
                role_tokens(ty, &role, variant.as_deref(), &face_of)
            )
        })
        .collect();
    let initials = &ty["avatar_initials"];
    format!(
        "TypeTokens {{ faces: Faces {{ {} }}, roles: TypeSet {{ {} }}, initials: {}, initials_size_factor: {}, \
         tile_monogram: {}, tile_monogram_size_factor: {}, title_fallback: {} }}",
        faces.join(", "),
        roles.join(",\n"),
        face_weight(initials),
        float(&initials["size_factor"]),
        face_weight(&initials["tile"]),
        float(&initials["tile"]["size_factor"]),
        face_weight(&ty["title_fallback"])
    )
}

fn face(f: &Value) -> String {
    let styles: Vec<String> = arr(&f["styles"])
        .iter()
        .map(|s| {
            format!(
                "FaceStyle {{ weight: {}, italic: {} }}",
                float(&s["weight"]),
                s["italic"] == true
            )
        })
        .collect();
    let files: Vec<String> = arr(&f["files"])
        .iter()
        .map(|file| string(str_of(file)))
        .collect();
    let reserved = f.get("reserved_name").map_or("None".to_owned(), |n| {
        format!("Some({})", string(str_of(n)))
    });
    format!(
        "Face {{ family: {}, designer: {}, styles: &[{}], files: &[{}], licence: {}, reserved_name: {reserved} }}",
        string(str_of(&f["family"])),
        string(str_of(&f["designer"])),
        styles.join(", "),
        files.join(", "),
        string(str_of(&f["licence"]))
    )
}

fn face_weight(v: &Value) -> String {
    format!(
        "FaceWeight {{ face: FaceRole::{}, weight: {} }}",
        pascal(str_of(&v["face"])),
        float(&v["weight"])
    )
}

/// A role, or one of its variants: the role's values with the variant's own on top.
fn role_tokens<'a>(
    ty: &Value,
    role: &str,
    variant: Option<&str>,
    face_of: &impl Fn(&str) -> &'a Value,
) -> String {
    let base = named(&ty["tokens"], role);
    let base_face = str_of(&base["face"]);
    assert_eq!(
        base["family"],
        face_of(base_face)["family"],
        "{role}'s family is its face's"
    );
    let tnum = base
        .get("features")
        .is_some_and(|f| arr(f).iter().any(|f| f[0] == "tnum" && f[1] == 1));
    let (mut size, mut line_height, mut weight) = (
        num(&base["size"]),
        num(&base["line_height"]),
        num(&base["weight"]),
    );
    let mut face = base_face;
    if let Some(v) = variant {
        let pick = |kind: &str| base.get(kind).and_then(|m| m.get(v)).map(num);
        size = pick("sizes").unwrap_or(size);
        line_height = pick("line_heights").unwrap_or(line_height);
        weight = pick("weights").unwrap_or(weight);
        if let Some(f) = base.get("variant_faces").and_then(|m| m.get(v)) {
            face = str_of(&f["face"]);
        }
        let known = ["sizes", "line_heights", "weights", "variant_faces"]
            .iter()
            .any(|k| base.get(*k).is_some_and(|m| m.get(v).is_some()));
        assert!(known, "{role} has no values for its {v} variant");
    }
    // Another face's figures are its own: only a code (fixed-width) face may stand in.
    let tnum = if face == base_face {
        tnum
    } else {
        assert_eq!(
            face, "code",
            "{role}/{variant:?} moves to the {face} face: decide its figures"
        );
        false
    };
    format!(
        "RoleTokens::new(FaceRole::{}, [{}, {}, {}], {tnum}, {})",
        pascal(face),
        super::text::float_of(size),
        super::text::float_of(line_height),
        super::text::float_of(weight),
        float(&base["tracking_wish"])
    )
}

fn motion(json: &Value, id: &str) -> String {
    let own = &json["identities"][id]["motion"];
    let durations: Vec<String> = arr(&json["shared"]["motion"]["durations"])
        .iter()
        .map(|t| {
            let name = str_of(&t["name"]);
            let source = if t.get("in").is_some() {
                t
            } else {
                named(&own["durations"], name)
            };
            format!(
                "{}: DurationPair::ms({}, {})",
                field(name, "duration-", "d"),
                num(&source["in"]) as u64,
                num(&source["exit"]) as u64
            )
        })
        .collect();
    // A shared value, or the identity's own.
    let shared_or_own = |set: &str, prefix: &str, value: &dyn Fn(&Value) -> String| -> String {
        arr(&json["shared"]["motion"][set])
            .iter()
            .map(|t| {
                let name = str_of(&t["name"]);
                let source = if t.get("value").is_some() {
                    t
                } else {
                    named(&own[set], name)
                };
                format!("{}: {}", field(name, prefix, "d"), value(&source["value"]))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let delays = shared_or_own("delays", "delay-", &super::text::millis);
    let moves = shared_or_own("moves", "move-", &px);
    let easings = values(&own["easings"], "ease-", |t| {
        let curve = if t["cubic_bezier"].is_null() {
            "None".to_owned()
        } else {
            let points: Vec<String> = arr(&t["cubic_bezier"]).iter().map(float).collect();
            format!("Some([{}])", points.join(", "))
        };
        format!(
            "EasingToken {{ cubic_bezier: {curve}, svg: Easing::{} }}",
            str_of(&t["svg_easing"])
        )
    });
    let springs = values(&own["springs"], "spring-", |t| {
        format!(
            "SpringConfig::new({}, {}, {})",
            float(&t["stiffness"]),
            float(&t["damping"]),
            float(&t["mass"])
        )
    });
    let b = &own["burst"];
    let pair =
        |k: &str, f: &dyn Fn(&Value) -> String| format!("[{}, {}]", f(&b[k][0]), f(&b[k][1]));
    let burst = format!(
        "Burst {{ dots: {}, radius: {}, scale: {}, alpha: {}, emoji_from_scale: {}, emoji_max: {} }}",
        num(&b["dots"]) as u32,
        pair("radius_px", &px),
        pair("scale", &float),
        pair("alpha", &float),
        float(&b["emoji_from_scale"]),
        px(&b["emoji_max_px"])
    );
    for set in ["easings", "springs"] {
        let shared: Vec<String> = super::names(&json["shared"]["motion"][set]);
        assert_eq!(
            super::names(&own[set]),
            shared,
            "{id}'s {set} are the shared ones, in order"
        );
    }
    format!(
        "MotionTokens {{ durations: DurationSet {{ {} }}, delays: DelaySet {{ {delays} }}, \
         moves: MoveSet {{ {moves} }}, easings: EasingSet {{ {easings} }}, \
         springs: SpringSet {{ {springs} }}, icon: {}, burst: {burst} }}",
        durations.join(", "),
        icon_motion_value(json, id)
    )
}

fn weight(value: &Value) -> String {
    format!("IconWeight::{}", pascal(str_of(value)))
}
