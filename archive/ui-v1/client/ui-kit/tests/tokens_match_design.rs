//! Token snapshot test: the Rust tokens must equal `docs/design/design-tokens.json`,
//! the design language's source of truth. Change the document first, then the code.

// Test-only helpers: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use kizuna_ui_kit::motion::{DURATIONS, EASINGS, SPRINGS};
use kizuna_ui_kit::tokens::{
    COLOR_TOKENS, Hex, INK, LAYOUT, RADII, SCALES, SHADOWS, SPACING, ShadowLayer, SizeToken,
    Variant,
};
use kizuna_ui_kit::typography::{Family, TYPE_STYLES};
use serde_json::Value;

const DESIGN: &str = include_str!("../../../docs/design/design-tokens.json");

fn design() -> Value {
    serde_json::from_str(DESIGN).expect("design-tokens.json parses")
}

fn tokens<'a>(design: &'a Value, group: &str) -> &'a Vec<Value> {
    design[group]["tokens"]
        .as_array()
        .unwrap_or_else(|| panic!("{group}.tokens"))
}

/// `#rrggbb` or `#rrggbbaa` → `0xRRGGBBAA`.
fn hex(css: &str) -> Hex {
    let digits = css.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or_else(|_| panic!("bad colour {css}"));
    if digits.len() == 6 {
        (value << 8) | 0xff
    } else {
        value
    }
}

fn number(text: &str, unit: &str) -> f32 {
    text.trim_end_matches(unit)
        .parse()
        .unwrap_or_else(|_| panic!("bad {unit} value {text}"))
}

#[test]
fn semantic_colours_match() {
    let design = design();
    let semantic: Vec<&Value> = tokens(&design, "color")
        .iter()
        .filter(|t| t["value"].is_object())
        .collect();
    assert_eq!(
        semantic.len(),
        COLOR_TOKENS.len(),
        "same number of semantic tokens"
    );
    for (json, rust) in semantic.iter().zip(COLOR_TOKENS) {
        assert_eq!(json["name"], rust.name, "same order");
        assert_eq!(json["usage"], rust.usage, "{}", rust.name);
        for variant in Variant::ALL {
            let expected = hex(json["value"][variant.id()].as_str().unwrap());
            assert_eq!(
                rust.value(variant),
                expected,
                "{} in {}: {:#010x} != {:#010x}",
                rust.name,
                variant.id(),
                rust.value(variant),
                expected
            );
        }
    }
}

#[test]
fn colour_scales_and_ink_match() {
    let design = design();
    let mut checked = 0;
    for t in tokens(&design, "color")
        .iter()
        .filter(|t| t["value"].is_string())
    {
        let name = t["name"].as_str().unwrap();
        let expected = hex(t["value"].as_str().unwrap());
        let (scale, step) = name.rsplit_once('-').unwrap();
        let actual = if scale == "ink" {
            INK[step.parse::<usize>().unwrap()]
        } else {
            SCALES
                .iter()
                .find(|s| s.name == scale)
                .unwrap()
                .at(step.parse().unwrap())
        };
        assert_eq!(actual, expected, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 5 * 11 + 8);
}

/// Parses `0 1px 2px rgba(0,0,0,0.40), inset 0 1px 0 rgba(255,255,255,0.06)`.
fn parse_shadow(css: &str) -> Vec<ShadowLayer> {
    if css == "none" {
        return Vec::new();
    }
    css.split("), ")
        .map(|layer| {
            let layer = layer.trim_end_matches(')');
            let (geometry, rgba) = layer.split_once("rgba(").expect("rgba colour");
            let inset = geometry.trim_start().starts_with("inset");
            let lengths: Vec<f32> = geometry
                .split_whitespace()
                .filter(|w| *w != "inset")
                .map(|w| number(w, "px"))
                .collect();
            let parts: Vec<f32> = rgba.split(',').map(|p| p.trim().parse().unwrap()).collect();
            let rgb = ((parts[0] as u32) << 16) | ((parts[1] as u32) << 8) | parts[2] as u32;
            ShadowLayer {
                x: lengths[0],
                y: lengths[1],
                blur: lengths.get(2).copied().unwrap_or(0.0),
                spread: lengths.get(3).copied().unwrap_or(0.0),
                rgb,
                alpha: parts[3],
                inset,
            }
        })
        .collect()
}

#[test]
fn shadows_match() {
    let design = design();
    let json = tokens(&design, "shadow");
    assert_eq!(json.len(), SHADOWS.len());
    for (j, rust) in json.iter().zip(SHADOWS) {
        assert_eq!(j["name"], rust.name);
        for variant in Variant::ALL {
            let expected = parse_shadow(j["value"][variant.id()].as_str().unwrap());
            assert_eq!(
                rust.layers(variant),
                expected.as_slice(),
                "{} in {}",
                rust.name,
                variant.id()
            );
        }
    }
}

fn sizes_match(group: &str, rust: &[SizeToken]) {
    let design = design();
    let json = tokens(&design, group);
    assert_eq!(json.len(), rust.len(), "{group}: same number of tokens");
    for (j, r) in json.iter().zip(rust) {
        assert_eq!(j["name"], r.name);
        assert_eq!(
            number(j["value"].as_str().unwrap(), "px"),
            r.px,
            "{}",
            r.name
        );
        assert_eq!(j["usage"], r.usage, "{}", r.name);
    }
}

#[test]
fn spacing_radius_and_layout_match() {
    sizes_match("spacing", SPACING);
    sizes_match("radius", RADII);
    sizes_match("layout", LAYOUT);
}

#[test]
fn motion_matches() {
    let design = design();
    let json = tokens(&design, "duration");
    assert_eq!(json.len(), DURATIONS.len());
    for (j, r) in json.iter().zip(DURATIONS) {
        assert_eq!(j["name"], r.name);
        let ms = number(j["value"].as_str().unwrap(), "ms");
        assert_eq!(r.duration.as_millis(), ms as u128, "{}", r.name);
    }

    let json = tokens(&design, "easing");
    assert_eq!(json.len(), EASINGS.len());
    for (j, r) in json.iter().zip(EASINGS) {
        assert_eq!(j["name"], r.name);
        let value = j["value"].as_str().unwrap();
        let c = r.curve;
        let expected = if value == "linear" {
            [0.0, 0.0, 1.0, 1.0]
        } else {
            let inner = value
                .trim_start_matches("cubic-bezier(")
                .trim_end_matches(')');
            let v: Vec<f32> = inner
                .split(',')
                .map(|p| p.trim().parse().unwrap())
                .collect();
            [v[0], v[1], v[2], v[3]]
        };
        assert_eq!([c.x1, c.y1, c.x2, c.y2], expected, "{}", r.name);
    }

    let json = tokens(&design, "spring");
    assert_eq!(json.len(), SPRINGS.len());
    for (j, r) in json.iter().zip(SPRINGS) {
        assert_eq!(j["name"], r.name);
        let v: Vec<f32> = j["value"]
            .as_str()
            .unwrap()
            .split(' ')
            .map(|p| p.parse().unwrap())
            .collect();
        assert_eq!(
            [r.config.stiffness, r.config.damping, r.config.mass],
            [v[0], v[1], v[2]],
            "{}",
            r.name
        );
    }
}

#[test]
fn type_ramp_matches() {
    let design = design();
    let styles: Vec<(&str, &Value)> = design["type"]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| {
            let family = g["family"].as_str().unwrap();
            g["styles"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |s| (family, s))
        })
        .collect();
    assert_eq!(styles.len(), TYPE_STYLES.len());
    for ((family, j), r) in styles.iter().zip(TYPE_STYLES.iter()) {
        assert_eq!(j["name"], r.name);
        assert_eq!(
            *family,
            if r.family == Family::Sans {
                "sans"
            } else {
                "mono"
            },
            "{}",
            r.name
        );
        assert_eq!(
            number(j["fontSize"].as_str().unwrap(), "px"),
            r.size,
            "{}",
            r.name
        );
        assert_eq!(
            number(j["lineHeight"].as_str().unwrap(), "px"),
            r.line_height,
            "{}",
            r.name
        );
        assert_eq!(
            j["fontWeight"].as_f64().unwrap() as f32,
            r.weight,
            "{}",
            r.name
        );
        assert_eq!(j["usage"], r.usage, "{}", r.name);
        assert_eq!(j["sample"], r.sample, "{}", r.name);
    }
}
