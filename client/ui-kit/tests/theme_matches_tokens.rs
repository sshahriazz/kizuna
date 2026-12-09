//! The theme snapshot: every theme the kit can show (3 identities × 4 themes × 2 densities) is
//! built through `Theme::new` and checked, value by value, against
//! `docs/design/design-tokens.json` read directly, not through the generator. So a mistake in
//! the generator, in the generated data or in how the theme resolves it fails here.

mod support;

use std::time::Duration;

use gpui::{FontWeight, Pixels, point, px};
use kizuna_ui_kit::theme::{Elevation, Theme, hsla};
use kizuna_ui_kit::tokens::{ColorSet, Density, Identity, TypeSet, Variant};
use serde_json::Value;

use support::{arr, design, hex, named, num, str_of};

/// Every theme, with its identity's JSON block and its theme id.
fn each_theme(mut check: impl FnMut(&Value, &str, Density, &Theme)) {
    let json = design();
    let themes = arr(&json["themes"]);
    assert_eq!(themes.len(), Variant::ALL.len());
    for identity in Identity::ALL {
        let block = &json["identities"][identity.tokens().meta.id];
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

fn label(block: &Value, theme: &str, density: Density) -> String {
    format!("{} {theme} {}", str_of(&block["meta"]["id"]), density.id())
}

#[test]
fn colours_match() {
    each_theme(|block, theme, density, built| {
        let tokens = arr(&block["color"]["tokens"]);
        assert_eq!(
            tokens.len(),
            ColorSet::<()>::NAMES.len(),
            "every colour token is in the set"
        );
        for token in tokens {
            let name = str_of(&token["name"]);
            let want = hsla(hex(&token["value"][theme]));
            assert_eq!(
                built.colors.get(name),
                Some(&want),
                "{name} in {}",
                label(block, theme, density)
            );
        }
    });
}

#[test]
fn shapes_match() {
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        for token in arr(&block["radius"]["tokens"]) {
            let name = str_of(&token["name"]);
            assert_eq!(
                built.radius.get(name),
                Some(&px(num(&token["value"]))),
                "{name} in {at}"
            );
        }
        for token in arr(&block["corner"]["tokens"]) {
            let name = str_of(&token["name"]);
            let corner = built.corner.get(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(corner.fraction, num(&token["fraction"]), "{name} in {at}");
            assert_eq!(
                corner.max,
                token["max"].as_f64().map(|max| px(max as f32)),
                "{name} in {at}"
            );
        }
        for token in arr(&block["line"]["tokens"]) {
            let name = str_of(&token["name"]);
            assert_eq!(
                built.line.get(name),
                Some(&px(num(&token["width"]))),
                "{name} in {at}"
            );
        }
    });
}

/// A scale's `length(name)`.
type Lookup<'a> = dyn Fn(&str) -> Option<Pixels> + 'a;

#[test]
fn space_sizes_and_layout_match_in_both_densities() {
    let json = design();
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let groups: [(&str, &Lookup); 3] = [
            ("space", &|name| built.space.length(name)),
            ("size", &|name| built.size.length(name)),
            ("layout", &|name| built.layout.length(name)),
        ];
        for (group, length) in groups {
            for token in arr(&json["shared"][group]["tokens"]) {
                let name = str_of(&token["name"]);
                let value = if token["density"] == true {
                    &named(&block["density"]["tokens"], name)[density.id()]
                } else {
                    &token["value"]
                };
                if let Some(value) = value.as_f64() {
                    assert_eq!(length(name), Some(px(value as f32)), "{name} in {at}");
                }
            }
        }
    });
}

#[test]
fn size_classes_and_short_windows_match() {
    let json = design();
    let classes = &json["shared"]["layout"]["size_classes"];
    let class = |id: &str| named_by(classes, "id", id);
    each_theme(|block, _, density, built| {
        let layout = &built.layout;
        assert_eq!(layout.window_min_width, px(num(&class("compact")["min"])));
        assert_eq!(layout.breakpoint_medium, px(num(&class("medium")["from"])));
        assert_eq!(layout.breakpoint_wide, px(num(&class("wide")["from"])));
        assert_eq!(layout.breakpoint_short, px(num(&class("short")["below"])));
        let short = &class("short")["rules"];
        assert_eq!(
            layout.short_composer_max_fraction,
            num(&short["composer_max_fraction"])
        );
        let short_class = kizuna_ui_kit::responsive::WindowClass {
            width: kizuna_ui_kit::responsive::SizeClass::Wide,
            short: true,
        };
        let header = named(
            &block["density"]["tokens"],
            str_of(&short["header"]["token"]),
        );
        let want = px(num(&header[str_of(&short["header"]["density"])]));
        assert_eq!(built.pane_header(short_class), want, "{}", density.id());
    });
}

#[test]
fn shadows_match_and_are_built_once() {
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        for token in arr(&block["elevation"]["tokens"]) {
            let name = str_of(&token["name"]);
            let layers = arr(&token["layers"][theme]);
            let shadows = built.shadow.get(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(shadows.len(), layers.len(), "{name} in {at}");
            for (shadow, layer) in shadows.iter().zip(layers) {
                let offset = point(px(num(&layer["offset_x"])), px(num(&layer["offset_y"])));
                assert_eq!(shadow.offset, offset, "{name} in {at}");
                assert_eq!(
                    shadow.blur_radius,
                    px(num(&layer["blur_radius"])),
                    "{name} in {at}"
                );
                assert_eq!(
                    shadow.spread_radius,
                    px(num(&layer["spread_radius"])),
                    "{name} in {at}"
                );
                assert_eq!(shadow.inset, layer["inset"] == true, "{name} in {at}");
                assert_eq!(shadow.color, hsla(hex(&layer["rgba"])), "{name} in {at}");
            }
        }
    });
}

#[test]
fn elevation_levels_and_edges_match() {
    let json = design();
    each_theme(|block, theme, _, built| {
        for (elevation, level) in Elevation::ALL
            .into_iter()
            .zip(arr(&json["shared"]["elevation"]["levels"]))
        {
            assert_eq!(elevation.level() as f32, num(&level["level"]));
            let shadow = built
                .shadow
                .get(str_of(&level["shadow"]))
                .expect("a shadow token");
            assert_eq!(built.elevation(elevation), shadow.as_slice());
            let edge = level["edge"].get(theme).map(|name| {
                let token = named(&block["color"]["tokens"], str_of(name));
                hsla(hex(&token["value"][theme]))
            });
            assert_eq!(built.edge(elevation), edge, "{elevation:?} in {theme}");
        }
    });
}

/// `(token name, size, line height, weight, face, tabular)` for each role and variant.
fn ramp(block: &Value) -> Vec<(String, f32, f32, f32, String, bool)> {
    let mut out = Vec::new();
    for role in arr(&block["type"]["tokens"]) {
        let name = str_of(&role["name"]);
        let face = str_of(&role["face"]).to_owned();
        let tnum = role
            .get("features")
            .is_some_and(|f| arr(f).iter().any(|f| f[0] == "tnum"));
        let base = (
            num(&role["size"]),
            num(&role["line_height"]),
            num(&role["weight"]),
        );
        out.push((name.to_owned(), base.0, base.1, base.2, face.clone(), tnum));
        let mut variants: Vec<&String> = ["sizes", "line_heights", "weights", "variant_faces"]
            .iter()
            .filter_map(|kind| role.get(*kind)?.as_object())
            .flat_map(|map| map.keys())
            .collect();
        variants.sort();
        variants.dedup();
        for variant in variants {
            let pick =
                |kind: &str, or: f32| role.get(kind).and_then(|m| m.get(variant)).map_or(or, num);
            let vface = role.get("variant_faces").and_then(|m| m.get(variant));
            let vface = vface.map_or(face.clone(), |f| str_of(&f["face"]).to_owned());
            let tabular = tnum && vface == face;
            out.push((
                format!("{name}/{variant}"),
                pick("sizes", base.0),
                pick("line_heights", base.1),
                pick("weights", base.2),
                vface,
                tabular,
            ));
        }
    }
    out
}

#[test]
fn the_type_ramp_matches_at_every_font_size() {
    let json = design();
    for identity in Identity::ALL {
        let block = &json["identities"][identity.tokens().meta.id];
        let family = |face: &str| {
            str_of(&named_by(&block["type"]["faces"], "id", face)["family"]).to_owned()
        };
        let roles = ramp(block);
        assert_eq!(
            roles.len(),
            TypeSet::<()>::NAMES.len(),
            "{identity:?}: every role and variant"
        );
        for scale in [0.9, 1.0, 1.15, 1.3] {
            let theme = Theme::new(identity, Variant::Light, Density::Comfortable, scale);
            for (name, size, line_height, weight, face, tabular) in &roles {
                let style = theme.text.get(name).unwrap_or_else(|| panic!("{name}"));
                let at = format!("{identity:?} {name} at {scale}");
                assert_eq!(style.size, px(size * scale), "{at}");
                assert_eq!(style.line_height, px((line_height * scale).round()), "{at}");
                assert_eq!(style.weight, FontWeight(*weight), "{at}");
                assert_eq!(style.family.as_ref(), family(face), "{at}");
                assert_eq!(
                    !style.features.tag_value_list().is_empty(),
                    *tabular,
                    "{at}: tnum"
                );
            }
        }
        // The setting's range holds.
        let [min, max] = kizuna_ui_kit::tokens::TEXT_SCALE;
        assert_eq!(
            Theme::new(identity, Variant::Light, Density::Compact, 2.0).text_scale(),
            max
        );
        assert_eq!(
            Theme::new(identity, Variant::Light, Density::Compact, 0.5).text_scale(),
            min
        );
    }
}

#[test]
fn density_picks_the_message_text() {
    let json = design();
    let message = named_by(&json["shared"]["density"]["type"], "what", "message-text");
    each_theme(|_, _, density, built| {
        let role = str_of(&message[density.id()]);
        assert_eq!(
            Some(built.message_text()),
            built.text.get(role),
            "{}",
            density.id()
        );
    });
}

#[test]
fn motion_matches() {
    let json = design();
    let shared = &json["shared"]["motion"];
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let own = &block["motion"];
        for token in arr(&shared["durations"]) {
            let name = str_of(&token["name"]);
            let source = if token.get("in").is_some() {
                token
            } else {
                named(&own["durations"], name)
            };
            let pair = built
                .motion
                .duration
                .get(name)
                .unwrap_or_else(|| panic!("{name}"));
            assert_eq!(
                pair.enter,
                Duration::from_millis(num(&source["in"]) as u64),
                "{name} in {at}"
            );
            assert_eq!(
                pair.exit,
                Duration::from_millis(num(&source["exit"]) as u64),
                "{name} in {at}"
            );
        }
        for token in arr(&shared["delays"]) {
            let name = str_of(&token["name"]);
            let source = if token.get("value").is_some() {
                token
            } else {
                named(&own["delays"], name)
            };
            let want = Duration::from_millis(num(&source["value"]) as u64);
            assert_eq!(built.motion.delay.get(name), Some(&want), "{name} in {at}");
        }
        for token in arr(&shared["moves"]) {
            let name = str_of(&token["name"]);
            let source = if token.get("value").is_some() {
                token
            } else {
                named(&own["moves"], name)
            };
            assert_eq!(
                built.motion.moves.get(name),
                Some(&px(num(&source["value"]))),
                "{name} in {at}"
            );
        }
        for token in arr(&own["easings"]) {
            let name = str_of(&token["name"]);
            let easing = built
                .motion
                .easing
                .get(name)
                .unwrap_or_else(|| panic!("{name}"));
            let want = token["cubic_bezier"].as_array().map(|c| {
                let v: Vec<f32> = c.iter().map(num).collect();
                [v[0], v[1], v[2], v[3]]
            });
            assert_eq!(easing.cubic_bezier, want, "{name} in {at}");
        }
    });
}

#[test]
fn structure_variants_and_icon_weights_match() {
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let variants = &built.variants;
        let chosen = [
            ("message-time", format!("{:?}", variants.message_time)),
            ("day-divider", format!("{:?}", variants.day_divider)),
            ("presence-shape", format!("{:?}", variants.presence_shape)),
            ("workspace-hint", format!("{:?}", variants.workspace_hint)),
            ("typing-dots", format!("{:?}", variants.typing_dots)),
            ("bell", format!("{:?}", variants.bell)),
        ];
        let tokens = arr(&block["variants"]["tokens"]);
        assert_eq!(
            tokens.len(),
            chosen.len(),
            "every structure variant is on the theme"
        );
        for (name, value) in chosen {
            let choice =
                str_of(&named(&block["variants"]["tokens"], name)["choice"]).replace('-', "");
            assert_eq!(value.to_lowercase(), choice, "{name} in {at}");
        }
        assert_eq!(
            built.icons.weight.id(),
            str_of(&block["icons"]["weight"]),
            "{at}"
        );
        assert_eq!(
            built.icons.mark_weight.id(),
            str_of(&block["icons"]["mark_weight"]),
            "{at}"
        );
        assert_eq!(
            built.icons.active_weight.id(),
            str_of(&block["icons"]["active_weight"]),
            "{at}"
        );
    });
}

fn named_by<'a>(list: &'a Value, key: &str, id: &str) -> &'a Value {
    arr(list)
        .iter()
        .find(|item| item[key] == id)
        .unwrap_or_else(|| panic!("no {key} {id}"))
}
