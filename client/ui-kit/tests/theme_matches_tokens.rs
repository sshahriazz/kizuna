//! The theme snapshot, part 1 (colour, shape, space, size, layout, depth, structure): every
//! theme the kit can show (3 identities × 4 themes × 2 densities) is built through
//! `Theme::new` and checked, value by value, against `docs/design/design-tokens.json` read
//! directly, not through the generator. So a mistake in the generator, in the generated data or
//! in how the theme resolves it fails here. Type and motion are in `type_matches_tokens.rs` and
//! `motion_matches_tokens.rs`.

mod support;

use gpui::{Pixels, point, px};
use kizuna_ui_kit::responsive::{SizeClass, WindowClass};
use kizuna_ui_kit::theme::{Contrast, Elevation, Mode, OsAppearance, Preferences, Tone, hsla};
use kizuna_ui_kit::tokens::{ColorSet, Density, Variant};
use serde_json::Value;

use support::{arr, design, each_theme, hex, label, named, named_by, num, pixels, str_of};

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
            let at = label(block, theme, density);
            assert_eq!(built.colors.get(name), Some(&want), "{name} in {at}");
        }
    });
}

#[test]
fn tones_are_their_tokens() {
    each_theme(|block, theme, _, built| {
        let colour =
            |name: &str| hsla(hex(&named(&block["color"]["tokens"], name)["value"][theme]));
        let neutral = built.tone(Tone::Neutral);
        assert_eq!(neutral.bg, colour("bg-control"));
        assert_eq!(neutral.border, colour("border-edge"), "docs/04 §9.7");
        assert_eq!(neutral.text, colour("text-secondary"));
        assert_eq!(neutral.solid, colour("text-muted"));
        let accent = built.tone(Tone::Accent);
        let want = [
            "accent-subtle",
            "accent-border",
            "accent-text",
            "accent-solid",
        ]
        .map(colour);
        assert_eq!([accent.bg, accent.border, accent.text, accent.solid], want);
        for (tone, name) in [
            (Tone::Success, "success"),
            (Tone::Warning, "warning"),
            (Tone::Danger, "danger"),
            (Tone::Info, "info"),
        ] {
            let t = built.tone(tone);
            let want =
                ["bg", "border", "text", "solid"].map(|part| colour(&format!("{name}-{part}")));
            assert_eq!([t.bg, t.border, t.text, t.solid], want, "{name}");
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
                Some(&pixels(&token["value"])),
                "{name} in {at}"
            );
        }
        for token in arr(&block["corner"]["tokens"]) {
            let name = str_of(&token["name"]);
            let corner = built.corner.get(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(corner.fraction, num(&token["fraction"]), "{name} in {at}");
            let max = token["max"].as_f64().map(|max| px(max as f32));
            assert_eq!(corner.max, max, "{name} in {at}");
        }
        for token in arr(&block["line"]["tokens"]) {
            let name = str_of(&token["name"]);
            assert_eq!(
                built.line.get(name),
                Some(&pixels(&token["width"])),
                "{name} in {at}"
            );
        }
    });
}

/// A scale's `length(name)` and `part(name, part)`.
type Length<'a> = dyn Fn(&str) -> Option<Pixels> + 'a;
type Part<'a> = dyn Fn(&str, &str) -> Option<Pixels> + 'a;

#[test]
fn space_sizes_and_layout_match_in_both_densities() {
    let json = design();
    let mut parts_seen = 0;
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let no_parts = |_: &str, _: &str| None;
        let groups: [(&str, &Length, &Part); 3] = [
            ("space", &|name| built.space.length(name), &|n, p| {
                built.space.part(n, p)
            }),
            ("size", &|name| built.size.length(name), &|n, p| {
                built.size.part(n, p)
            }),
            ("layout", &|name| built.layout.length(name), &no_parts),
        ];
        for (group, length, part) in groups {
            for token in arr(&json["shared"][group]["tokens"]) {
                let name = str_of(&token["name"]);
                let value = if token["density"] == true {
                    &named(&block["density"]["tokens"], name)[density.id()]
                } else {
                    &token["value"]
                };
                match value {
                    Value::Object(parts) => {
                        for (key, value) in parts {
                            assert_eq!(
                                part(name, key),
                                Some(pixels(value)),
                                "{name}.{key} in {at}"
                            );
                            parts_seen += 1;
                        }
                    }
                    _ => assert_eq!(length(name), Some(pixels(value)), "{name} in {at}"),
                }
            }
        }
    });
    assert!(parts_seen > 0, "the tokens with parts were checked");
}

#[test]
fn presence_badges_and_the_smallest_target_match() {
    let json = design();
    let size = &json["shared"]["size"];
    each_theme(|block, theme, density, built| {
        let at = label(block, theme, density);
        let rows = arr(&size["presence"]);
        assert_eq!(built.size.presence.len(), rows.len(), "{at}");
        let length = |value: &Value| match value.as_str() {
            Some(token) => pixels(&named(&block["density"]["tokens"], token)[density.id()]),
            None => pixels(value),
        };
        for (badge, row) in built.size.presence.iter().zip(rows) {
            let up_to = arr(&row["avatars"]).iter().map(num).fold(0.0, f32::max);
            assert_eq!(badge.up_to, px(up_to), "{at}");
            assert_eq!(badge.badge, length(&row["badge"]), "{at}: up to {up_to}");
            assert_eq!(badge.ring, length(&row["ring"]), "{at}: up to {up_to}");
        }
        assert_eq!(built.size.min_target, pixels(&size["min_target"]), "{at}");
    });
}

#[test]
fn layout_rules_match() {
    let json = design();
    let rules = &json["shared"]["layout"]["rules"];
    each_theme(|_, _, _, built| {
        let layout = &built.layout;
        let lengths = [
            (
                layout.overlay_window_margin,
                &rules["overlay_window_margin"],
            ),
            (layout.toast_window_margin, &rules["toast_window_margin"]),
            (
                layout.compact_dialog_margin,
                &rules["compact_dialog_margin"],
            ),
            (layout.splitter_grab, &rules["splitter_grab"]),
            (layout.splitter_key_step, &rules["splitter_key_step"]),
            (layout.rail_top, &rules["rail_top"]),
            (layout.list_overdraw, &rules["list_overdraw"]),
            (
                layout.rail_unread_pill_height,
                &rules["rail_unread_pill"]["height"],
            ),
        ];
        for (built, want) in lengths {
            assert_eq!(built, pixels(want));
        }
        let fractions = [
            (
                layout.composer_max_fraction,
                &rules["composer_max_fraction"],
            ),
            (
                layout.compact_sheet_height_fraction,
                &rules["compact_sheet_height_fraction"],
            ),
            (
                layout.rail_active_pill_height_fraction,
                &rules["rail_active_pill"]["height_fraction"],
            ),
            (
                layout.splitter_collapse_fraction,
                &rules["splitter_collapse_fraction"],
            ),
        ];
        for (built, want) in fractions {
            assert_eq!(built, num(want));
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
        assert_eq!(layout.window_min_width, pixels(&class("compact")["min"]));
        assert_eq!(layout.breakpoint_medium, pixels(&class("medium")["from"]));
        assert_eq!(layout.breakpoint_wide, pixels(&class("wide")["from"]));
        assert_eq!(layout.breakpoint_short, pixels(&class("short")["below"]));
        let short = &class("short")["rules"];
        let class = |short| WindowClass {
            width: SizeClass::Wide,
            short,
        };
        assert_eq!(
            built.composer_max_fraction(class(true)),
            num(&short["composer_max_fraction"])
        );
        let header = named(
            &block["density"]["tokens"],
            str_of(&short["header"]["token"]),
        );
        let want = pixels(&header[str_of(&short["header"]["density"])]);
        assert_eq!(built.pane_header(class(true)), want, "{}", density.id());
        assert_eq!(built.pane_header(class(false)), built.layout.header);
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
                let offset = point(pixels(&layer["offset_x"]), pixels(&layer["offset_y"]));
                assert_eq!(shadow.offset, offset, "{name} in {at}");
                assert_eq!(
                    shadow.blur_radius,
                    pixels(&layer["blur_radius"]),
                    "{name} in {at}"
                );
                assert_eq!(
                    shadow.spread_radius,
                    pixels(&layer["spread_radius"]),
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
        let levels = arr(&json["shared"]["elevation"]["levels"]);
        assert_eq!(levels.len(), Elevation::ALL.len());
        for (elevation, level) in Elevation::ALL.into_iter().zip(levels) {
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
        let tokens = &block["variants"]["tokens"];
        assert_eq!(
            arr(tokens).len(),
            chosen.len(),
            "every structure variant is on the theme"
        );
        for (name, value) in chosen {
            let choice = str_of(&named(tokens, name)["choice"]).replace('-', "");
            assert_eq!(value.to_lowercase(), choice, "{name} in {at}");
        }
        let icons = &block["icons"];
        assert_eq!(built.icons.weight.id(), str_of(&icons["weight"]), "{at}");
        assert_eq!(
            built.icons.mark_weight.id(),
            str_of(&icons["mark_weight"]),
            "{at}"
        );
        assert_eq!(
            built.icons.active_weight.id(),
            str_of(&icons["active_weight"]),
            "{at}"
        );
    });
}

#[test]
fn preferences_find_the_documented_theme() {
    let json = design();
    let prefs = &json["preferences"];
    for row in arr(&prefs["theme_of"]) {
        let mode = match str_of(&row["mode"]) {
            "light" => Mode::Light,
            "dark" => Mode::Dark,
            other => panic!("mode {other}"),
        };
        let contrast = match str_of(&row["contrast"]) {
            "standard" => Contrast::Standard,
            "high" => Contrast::High,
            other => panic!("contrast {other}"),
        };
        let chosen = Preferences {
            mode,
            contrast,
            ..Preferences::default()
        };
        for os in [
            OsAppearance::default(),
            OsAppearance {
                dark: true,
                increase_contrast: true,
            },
        ] {
            assert_eq!(
                chosen.variant(os).id(),
                str_of(&row["theme"]),
                "{row}: the choice wins"
            );
        }
    }
    let defaults = Preferences::default();
    assert_eq!(defaults.identity, None, "unset until a person picks one");
    assert_eq!(prefs["mode"]["default"], "system");
    assert_eq!(defaults.mode, Mode::System);
    assert_eq!(prefs["contrast"]["default"], "system");
    assert_eq!(defaults.contrast, Contrast::System);
    let modes: Vec<&str> = arr(&json["shared"]["density"]["modes"])
        .iter()
        .map(|m| str_of(&m["id"]))
        .collect();
    assert_eq!(modes, Density::ALL.map(Density::id));
    assert_eq!(defaults.density.id(), str_of(&prefs["density"]["default"]));
    assert_eq!(arr(&json["themes"]).len(), Variant::ALL.len());
}
